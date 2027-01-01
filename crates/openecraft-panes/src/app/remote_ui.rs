//! Project server window and shared editing: opening and saving projects on the
//! project server, locks on pages and on the project data. Changes without a lock
//! request it; changes of what another user has locked are taken back. Local changes
//! replaced by the server's version are kept (`Remote::kept`) to be compared, exported
//! or taken over again.

use super::edit_copy;
use crate::remote::folders::FolderEdit;
use crate::remote::{Link, Remote};
use crate::server_save::{Settings, State};
use crate::session::Session;
use egui::RichText;
use openecraft_core::collab::{restore, valid_name, CopySource, Grant, Kept, KeptReason, Present, ProjectMeta, ProjectRight, ReadOnly, Right, Shared, Subject, Target};
use openecraft_core::model::Project;
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table};
use openecraft_parts::date_time_from_unix;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::HashMap;
use std::sync::Arc;

/// What the dialog of a server project's properties asks for.
#[derive(Clone, Copy)]
pub enum DraftAction {
    /// Create the copy, or save the changed properties.
    Confirm,
    Reload,
    Close,
}

/// The other user of the shared project `shared` holding the lock of page `page`, with their profile.
pub fn page_holder(prj: &Project, shared: Option<&Shared>, page: usize) -> Option<String> {
    let id = prj.pages.get(page)?.id;
    let shared = shared?;
    Some(shared.named(&shared.holder(Target::Page(id))?.user))
}

/// Who created a project on the server and when, and what it was copied from; none
/// if the server has no record (projects of earlier servers).
pub fn created_text(meta: &ProjectMeta, from: Option<&CopySource>) -> Option<String> {
    if meta.created_by.is_empty() && meta.created_at == 0 {
        return None;
    }
    let by = if meta.created_by.is_empty() { tr("Unknown") } else { meta.created_by.as_str() };
    let when = if meta.created_at == 0 { tr("Unknown").to_string() } else { utc(meta.created_at) };
    Some(match from {
        Some(from) => tr_fmt!("{}, {} (copy of {}, revision {})", by, when, from.name, from.revision),
        None => format!("{by}, {when}"),
    })
}

/// What to do with a kept copy of local changes.
#[derive(Clone, Copy)]
pub enum KeptAction {
    Compare,
    TakeOver,
    Export,
    Discard,
}

/// Created by, last changed by and last changed at as the project list shows them:
/// what the server does not know (projects of earlier servers) is named so.
pub fn meta_texts(meta: &ProjectMeta) -> [String; 3] {
    let known = |name: &str| if name.is_empty() { tr("Unknown").to_string() } else { name.to_string() };
    [known(&meta.created_by), known(&meta.changed_by), if meta.changed_at == 0 { tr("Unknown").to_string() } else { utc(meta.changed_at) }]
}

pub fn utc(secs: u64) -> String {
    format!("{} UTC", date_time_from_unix(secs))
}

/// What is dragged in the tree of the server's projects.
#[derive(Clone, Debug, PartialEq)]
enum Dragged {
    Project(String),
    Folder(String),
}

/// A click in the tree of the server's projects, done after it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum TreeAction {
    /// The project is selected (`true`: and opened).
    Select(String, bool),
    /// The project moves to the folder (`""`: the top level).
    Move(String, String),
    /// The folder moves into another one (`""`: the top level).
    MoveFolder(String, String),
    NewFolder(String),
    Rename(String),
    Delete(String),
}

/// The projects of the server in their folders as rows of a table: name, project, pages,
/// users, who created and changed them, when. Folders open and close with a click; projects
/// and folders are dragged onto a folder (or onto *Top level*) to move them there, and a
/// right click offers the same. Servers without folders show the projects alone.
#[allow(clippy::too_many_lines)]
pub fn project_tree(ui: &mut egui::Ui, remote: &mut Remote, selected: Option<&str>, has_user: bool) -> Vec<TreeAction> {
    use crate::remote::folders::{rows, Row};
    use openecraft_core::collab::folders::{folder_name, parent};
    let mut actions = Vec::new();
    let organize = remote.folders.is_some();
    let folders = remote.folders.clone().unwrap_or_default();
    let view = &mut remote.folder_view;
    let rows = rows(&folders, &remote.projects, &view.open, &view.filter);
    let searching = !view.filter.trim().is_empty();
    let dragging = egui::DragAndDrop::has_payload_of_type::<Dragged>(ui.ctx());
    let indent = |ui: &mut egui::Ui, depth: usize| ui.add_space(depth as f32 * 16.0);
    // Where a drop lands: a folder of the tree or the top level.
    let dropped = |r: &egui::Response, into: &str, actions: &mut Vec<TreeAction>| {
        if let Some(d) = r.dnd_release_payload::<Dragged>() {
            match &*d {
                Dragged::Project(name) => actions.push(TreeAction::Move(name.clone(), into.to_string())),
                Dragged::Folder(path) if parent(path) != into => actions.push(TreeAction::MoveFolder(path.clone(), into.to_string())),
                Dragged::Folder(_) => {}
            }
        }
    };
    if organize && dragging {
        let r = ui.selectable_label(false, RichText::new(tr("Top level")).italics()).on_hover_text(tr("Drop here to move to the top level"));
        dropped(&r, "", &mut actions);
    }
    let cols = [
        Column::new("name", tr("Name")),
        Column::new("project", tr("Project")),
        Column::new("pages", tr("Pages")),
        Column::new("users", tr("Users")),
        Column::new("created_by", tr("Created by")),
        Column::new("changed_by", tr("Last changed by")),
        Column::new("changed_at", tr("Last changed")),
    ];
    let mut table = Table::new(ui, "remote_projects", &cols).max_height(280.0);
    let row_texts: Vec<[String; 7]> = rows.iter().map(|row| match row {
        Row::Folder { path, projects, .. } => [folder_name(path).to_string(), tr_fmt!("{} projects", projects), String::new(), String::new(), String::new(), String::new(), String::new()],
        Row::Project { index, .. } => {
            let p = &remote.projects[*index];
            let [created_by, changed_by, changed_at] = meta_texts(&p.meta);
            [p.name.clone(), p.title.clone(), p.pages.to_string(), p.users.join(", "), created_by, changed_by, changed_at]
        }
    }).collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            row_texts.iter().take(500).map(|r| r[col].as_str()).collect()
        });
    } else if let Some(col) = table.auto_size_column() {
        table.fit_content(ui, col, row_texts.iter().map(|r| r[col].as_str()));
    }
    let mut order: Vec<usize> = (0..rows.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| sort.compare(&row_texts[a][sort.column], &row_texts[b][sort.column]));
    }
    let sorted = table.sort().is_some();
    table.hold_order(ui, &mut order);
    table.show(ui, order.len(), |_, _| {}, |_, mut tbl_row| {
        let idx = order[tbl_row.index()];
        let texts = &row_texts[idx];
        match &rows[idx] {
            Row::Folder { path, depth, open, projects } => {
                tbl_row.col(|ui| {
                    let r = ui
                        .horizontal(|ui| {
                            if !sorted {
                                indent(ui, *depth);
                            }
                            let (rect, toggle) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
                            icons::paint(ui.painter(), rect, if *open { Icon::ChevronDown } else { Icon::ChevronRight }, ui.visuals().weak_text_color());
                            icons::show(ui, Icon::FolderOpen, 16.0);
                            let r = ui.selectable_label(false, RichText::new(folder_name(path)).strong()).interact(egui::Sense::drag());
                            if !searching && (toggle.clicked() || r.clicked()) {
                                if *open {
                                    view.open.remove(path);
                                } else {
                                    view.open.insert(path.clone());
                                }
                            }
                            r
                        })
                        .inner;
                    if organize {
                        r.dnd_set_drag_payload(Dragged::Folder(path.clone()));
                        if r.dnd_hover_payload::<Dragged>().is_some() {
                            ui.painter().rect_stroke(r.rect.expand(1.0), 3.0, ui.visuals().selection.stroke, egui::StrokeKind::Outside);
                        }
                        dropped(&r, path, &mut actions);
                        r.context_menu(|ui| {
                            if ui.button(tr("New folder in it…")).clicked() {
                                actions.push(TreeAction::NewFolder(path.clone()));
                            }
                            if ui.button(tr("Rename folder…")).clicked() {
                                actions.push(TreeAction::Rename(path.clone()));
                            }
                            let empty = *projects == 0;
                            let delete = ui.add_enabled(empty, egui::Button::new(tr("Delete folder"))).on_disabled_hover_text(tr("Move the projects out of the folder first"));
                            if delete.clicked() {
                                actions.push(TreeAction::Delete(path.clone()));
                            }
                        });
                    }
                });
                tbl_row.col(|ui| {
                    ui.weak(&texts[1]);
                });
                for _ in 0..5 {
                    tbl_row.col(|_| {});
                }
            }
            Row::Project { index, depth } => {
                let p = &remote.projects[*index];
                tbl_row.col(|ui| {
                    let r = ui
                        .horizontal(|ui| {
                            if !sorted {
                                indent(ui, *depth + usize::from(organize));
                            }
                            ui.selectable_label(selected == Some(p.name.as_str()), &p.name).interact(egui::Sense::drag())
                        })
                        .inner;
                    // Where the projects lie in folders the row has a menu of its own.
                    let r = if organize { r } else { r.opens("server_project", &p.name, selected == Some(p.name.as_str())) };
                    if r.clicked() {
                        actions.push(TreeAction::Select(p.name.clone(), false));
                    }
                    if r.double_clicked() && has_user {
                        actions.push(TreeAction::Select(p.name.clone(), true));
                    }
                    if organize {
                        r.dnd_set_drag_payload(Dragged::Project(p.name.clone()));
                        r.context_menu(|ui| {
                            if ui.add_enabled(has_user, egui::Button::new(tr("Open project"))).clicked() {
                                actions.push(TreeAction::Select(p.name.clone(), true));
                            }
                            ui.menu_button(tr("Move to"), |ui| {
                                if !p.folder.is_empty() && ui.button(tr("Top level")).clicked() {
                                    actions.push(TreeAction::Move(p.name.clone(), String::new()));
                                }
                                for f in folders.iter().filter(|f| **f != p.folder) {
                                    if ui.button(f).clicked() {
                                        actions.push(TreeAction::Move(p.name.clone(), f.clone()));
                                    }
                                }
                            });
                        });
                    }
                });
                tbl_row.col(|ui| {
                    ui.add(egui::Label::new(&texts[1]).truncate()).on_hover_text(&texts[1]);
                });
                tbl_row.col(|ui| {
                    ui.label(&texts[2]);
                });
                tbl_row.col(|ui| {
                    ui.add(egui::Label::new(&texts[3]).truncate()).on_hover_text(&texts[3]);
                });
                tbl_row.col(|ui| {
                    let created = ui.add(egui::Label::new(&texts[4]).truncate());
                    if p.meta.created_at > 0 {
                        created.on_hover_text(tr_fmt!("Created {}", utc(p.meta.created_at)));
                    } else {
                        created.on_hover_text(&texts[4]);
                    }
                });
                tbl_row.col(|ui| {
                    ui.add(egui::Label::new(&texts[5]).truncate()).on_hover_text(&texts[5]);
                });
                tbl_row.col(|ui| {
                    ui.add(egui::Label::new(&texts[6]).truncate()).on_hover_text(&texts[6]);
                });
            }
        }
    });
    if rows.is_empty() && searching {
        ui.weak(tr("No projects found"));
    }
    actions
}

/// The row that names a new folder or renames one; `Some(path)` when confirmed.
pub fn folder_edit_row(ui: &mut egui::Ui, edit: &mut crate::remote::folders::FolderEdit, taken: &[String]) -> Option<Option<String>> {
    use openecraft_core::collab::folders::{folder_name, join, valid_folder, valid_folder_name};
    let mut answer = None;
    ui.horizontal(|ui| {
        match &edit.from {
            Some(from) => ui.label(tr_fmt!("Rename the folder {} to", folder_name(from))),
            None if edit.parent.is_empty() => ui.label(tr("New folder")),
            None => ui.label(tr_fmt!("New folder in {}", edit.parent)),
        };
        let r = ui.add(openecraft_ui::ui_kit::text_field(ui, &mut edit.name, 200.0).hint_text(tr("Name of the folder")));
        let path = join(&edit.parent, edit.name.trim());
        let ok = valid_folder_name(edit.name.trim()) && valid_folder(&path) && !taken.contains(&path);
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let confirm = ui.add_enabled(ok, egui::Button::new(tr("OK"))).on_disabled_hover_text(tr("A name not used in this folder, without /"));
        if ok && (confirm.clicked() || enter) {
            answer = Some(Some(path));
        }
        if ui.button(tr("Cancel")).clicked() {
            answer = Some(None);
        }
    });
    answer
}

/// A click of the Project server pane that changes the project, run after drawing by [`remote_step`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RemoteStep {
    /// Takes the version of the kept copy `i` over again where it differs from the open project (`restore_kept_edits`).
    RestoreKept(usize),
    /// Takes back the unsaved changes of a target this session has locked, then releases its lock (`revert_shared_edit`).
    RevertShared(Target),
}

/// The locks taking the kept copy `k` of `targets` over again needs: a page another user
/// removed comes back into the page list, which is project data.
fn locks_needed(k: &openecraft_core::collab::Kept, prj: &openecraft_core::model::Project, targets: &[Target]) -> Vec<Target> {
    let mut out = targets.to_vec();
    if targets.iter().any(|t| k.removed(prj, *t)) && !out.contains(&Target::Project) {
        out.push(Target::Project);
    }
    out
}

/// What the pane asks the window to do.
#[derive(Default)]
pub struct RemoteOut {
    /// Another server was typed: the project of the start is no longer waited for.
    pub server_changed: bool,
    /// Sign out (`true`: to change the user).
    pub sign_out: Option<bool>,
    /// The project of the server to open.
    pub open: Option<String>,
    /// Save, and release these locks afterwards.
    pub save: Option<Vec<Target>>,
    /// Compare the kept copy with the open project, or export it.
    pub kept: Option<(KeptAction, Box<Kept>)>,
    /// Show the properties of the open project.
    pub show_project: bool,
    /// End the shared session and go on with a local copy.
    pub work_locally: bool,
    /// What was taken over again.
    pub notice: Option<String>,
    pub error: Option<String>,
}

/// The project server: sign-in, its projects, the shared project. `backup`: the history state and the time of the
/// local recovery copy, told while the changes cannot be saved.
pub fn remote_pane(session: &mut Session, remote: &mut Remote, autosave: &mut Settings, backup: Option<&(u64, String)>, ui: &mut egui::Ui) -> RemoteOut {
    let mut out = RemoteOut::default();
    let step = ui.scope(|ui| {
        egui::ScrollArea::vertical().id_salt("remote_pane").auto_shrink([false, false]).show(ui, |ui| {
            let connected = remote.shared.is_some();
            let editable = !connected && !remote.sign_in.signed_in;
            let previous = (remote.url.clone(), remote.user.clone(), remote.token.clone());
            let mut login = false;
            let mut remember_changed = false;
            let sign_in = editable || remote.link == Link::SignedOut;
            let mut retry_token = false;
            // Signed out of an open project: the sign-in is what is asked for.
            let signed_out = (connected && sign_in).then_some(true);
            openecraft_ui::ui_kit::card(ui, |ui| {
                let field_w = (ui.available_width() - 130.0).clamp(150.0, 300.0);
                egui::CollapsingHeader::new(RichText::new(tr("Sign-in")).strong()).id_salt("remote_login_card").default_open(!connected).open(signed_out).show(ui, |ui| {
                    egui::Grid::new("remote_login").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                        ui.label(tr("Server"));
                        ui.add_enabled(editable, egui::TextEdit::singleline(&mut remote.url).desired_width(field_w));
                        ui.end_row();
                        ui.label(tr("User name"));
                        ui.add_enabled(editable, egui::TextEdit::singleline(&mut remote.user).desired_width(field_w));
                        ui.end_row();
                        ui.label(tr("Password"));
                        ui.horizontal_wrapped(|ui| {
                            let r = ui.add_enabled(sign_in, egui::TextEdit::singleline(&mut remote.password).password(true).desired_width((field_w - 80.0).max(120.0)));
                            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let can = sign_in && !remote.password.is_empty() && !remote.user.trim().is_empty() && !remote.busy();
                            if (ui.add_enabled(can, egui::Button::new(tr("Sign in"))).on_hover_text(tr("With a user account of the server; replaces the access token")).clicked() || enter) && can {
                                login = true;
                            }
                        });
                        ui.end_row();
                        ui.label(tr("Sign-in"));
                        let can_remember = remote.can_remember();
                        remember_changed = ui.add_enabled_ui(can_remember && !remote.busy(), |ui| ui.checkbox(&mut remote.sign_in.remember, tr("Keep me signed in"))).inner.changed();
                        ui.end_row();
                        ui.label(tr("Access token"));
                        let token = ui.add_enabled(sign_in, egui::TextEdit::singleline(&mut remote.token).password(true).desired_width(field_w));
                        if connected && token.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            retry_token = true;
                        }
                        ui.end_row();
                        if let Some(role) = remote.role {
                            ui.label(tr("Role"));
                            ui.label(tr(role.title()));
                            ui.end_row();
                        }
                        if connected && !remote.rights.is_empty() {
                            ui.label(tr("Rights"));
                            let rights: Vec<&str> = remote.rights.iter().map(|r| tr(r.title())).collect();
                            ui.add(egui::Label::new(rights.join(", ")).wrap());
                            ui.end_row();
                        }
                    });
                    if previous.0 != remote.url { out.server_changed = true; }
                    remote.credentials_edited(&previous.0, &previous.1, &previous.2);
                    if retry_token { remote.retry(); }
                    if login { remote.sign_in(); }
                    if remember_changed { remote.remember_changed(); }
                    ui.weak(remote.remember_hint());
                    ui.horizontal_wrapped(|ui| {
                        let can_sign_out = remote.sign_in.signed_in || !remote.token.is_empty() || remote.busy();
                        if ui.add_enabled(can_sign_out, egui::Button::new(tr("Sign out"))).clicked() {
                            out.sign_out = Some(false);
                        }
                        if ui.add_enabled(can_sign_out || !remote.user.is_empty(), egui::Button::new(tr("Change user…"))).clicked() {
                            out.sign_out = Some(true);
                        }
                        if !remote.sign_in.signed_in && remote.has_saved_sign_in() && ui.add_enabled(!remote.busy(), egui::Button::new(tr("Use saved sign-in"))).clicked() {
                            remote.use_saved_sign_in();
                        }
                    });
                    if remote.cloudflare_shown() {
                        ui.horizontal_wrapped(|ui| {
                            if remote.cloudflare_signed_in() {
                                ui.label(tr("Signed in with Cloudflare Access"));
                                if ui.add_enabled(!remote.busy(), egui::Button::new(tr("Sign out of Cloudflare Access"))).clicked() {
                                    remote.sign_out_cloudflare();
                                }
                            } else if remote.cloudflare.signing_in() {
                                ui.spinner();
                                ui.label(tr("Sign in with Cloudflare Access in the web browser…"));
                                if ui.button(tr("Cancel")).clicked() {
                                    remote.cancel_cloudflare_sign_in();
                                }
                            } else if ui.add_enabled(!remote.busy(), egui::Button::new(tr("Sign in with Cloudflare Access")))
                                .on_hover_text(tr("Signs in with Cloudflare Access in the web browser and saves the sign-in for this user of the computer; signing out removes it."))
                                .clicked()
                            {
                                remote.sign_in_cloudflare();
                            }
                        });
                    }
                });
                // Outside of the header, so that they are seen with the sign-in closed.
                if !remote.sign_in.notice.is_empty() { ui.label(&remote.sign_in.notice); }
                if !remote.sign_in.preference_error.is_empty() { ui.colored_label(crate::style::error(), &remote.sign_in.preference_error); }
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled_ui(!remote.busy(), |ui| icons::text_button(ui, Icon::Rotate, tr("List projects"))).inner.clicked() {
                        remote.list_again();
                    }
                    if remote.busy() {
                        ui.spinner();
                    }
                    ui.label(&remote.status);
                });
            });
            ui.add_space(6.0);
            if connected {
                openecraft_ui::ui_kit::card(ui, |ui| shared_section(session, remote, autosave, backup, ui, &mut out))
            } else {
                openecraft_ui::ui_kit::card(ui, |ui| projects_section(session, remote, ui, &mut out));
                None
            }
        }).inner
    })
    .inner;
    // After drawing: the clicks that change the project.
    if let Some(step) = step {
        match remote_step(session, remote, step) {
            Ok(what) if what.is_empty() => {}
            Ok(what) => out.notice = Some(tr_fmt!("Your version taken over: {}. Save to store it on the project server.", what.join(", "))),
            Err(e) => out.error = Some(e),
        }
    }
    out
}

fn projects_section(session: &mut Session, remote: &mut Remote, ui: &mut egui::Ui, out: &mut RemoteOut) {
    let has_user = remote.named();
    if !has_user {
        ui.colored_label(crate::style::lock(), tr("Enter a user name: other users see it on your locks."));
    }
    let mut open = None;
    let mut select = None;
    let selected = remote.selected.clone().filter(|s| remote.projects.iter().any(|p| &p.name == s));
    project_folders_bar(remote, ui);
    let actions = egui::ScrollArea::both()
        .id_salt("remote_projects_scroll")
        .max_height(320.0)
        .auto_shrink([false, true])
        .show(ui, |ui| project_tree(ui, remote, selected.as_deref(), has_user))
        .inner;
    for action in actions {
        match action {
            TreeAction::Select(name, opened) => {
                if opened {
                    open = Some(name.clone());
                }
                select = Some(name);
            }
            TreeAction::Move(name, folder) => remote.move_project(&name, &folder),
            TreeAction::MoveFolder(path, into) => {
                let to = openecraft_core::collab::folders::join(&into, openecraft_core::collab::folders::folder_name(&path));
                remote.rename_folder(&path, &to);
            }
            TreeAction::NewFolder(parent) => remote.folder_view.edit = Some(FolderEdit { parent, ..Default::default() }),
            TreeAction::Rename(path) => {
                let (parent, name) = (openecraft_core::collab::folders::parent(&path).to_string(), openecraft_core::collab::folders::folder_name(&path).to_string());
                remote.folder_view.edit = Some(FolderEdit { parent, from: Some(path), name });
            }
            TreeAction::Delete(path) => remote.delete_folder(&path),
        }
    }
    // What is done with the selected project.
    let mut show = None;
    let menu = row_menu::actions(ui, "server_project");
    ui.horizontal_wrapped(|ui| {
        let none = tr("Select a project in the list");
        if ui.add_enabled(has_user && selected.is_some(), egui::Button::new(tr("Open project"))).offered(tr("Open project")).refused(none).clicked() {
            open = selected.clone();
        }
        if ui
            .add_enabled(selected.is_some(), egui::Button::new(tr("Properties…")))
            .on_hover_text(tr("Shows the properties saved on the project server; you change them here if you may and nobody has locked the project data"))
            .offered(tr("Properties…"))
            .refused(none)
            .clicked()
        {
            show = Some(false);
        }
        if ui
            .add_enabled(has_user && selected.is_some(), egui::Button::new(tr("Copy project…")))
            .on_hover_text(tr("Creates a new project on the server from the saved state of this one; you set its name and properties first"))
            .offered(tr("Copy project…"))
            .refused(none)
            .clicked()
        {
            show = Some(true);
        }
    });
    menu.end_actions(ui.ctx());
    if select.is_some() {
        remote.selected = select;
    }
    if let (Some(copy), Some(name)) = (show, &selected) {
        remote.show_properties(name, copy);
    }
    out.open = open;
    ui.separator();
    ui.label(tr("Upload the current project as a new shared project:"));
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut remote.new_name).hint_text(tr("Name on the server")));
        let ok = has_user && valid_name(&remote.new_name);
        if ui.add_enabled_ui(ok, |ui| icons::text_button(ui, Icon::Upload, tr("Upload"))).inner
            .on_hover_text(tr("Letters, digits, space, - _ . (up to 64 characters)"))
            .clicked()
        {
            let name = remote.new_name.clone();
            remote.create(&name, &session.prj);
        }
    });
    // Taking a version over needs the open shared project: nothing to run here.
    let _ = kept_section(session, remote, ui, false, out);
}

/// The search across the folders, *New folder…* and the row that names a folder.
fn project_folders_bar(remote: &mut Remote, ui: &mut egui::Ui) {
    let organize = remote.folders.is_some();
    ui.horizontal(|ui| {
        let filter = &mut remote.folder_view.filter;
        let hint = if organize { tr("Search all folders…") } else { tr("Filter projects…") };
        ui.add(openecraft_ui::ui_kit::text_field(ui, filter, 200.0).hint_text(hint));
        if organize && ui.button(tr("New folder…")).on_hover_text(tr("A folder at the top level, shared with all users of the server")).clicked() {
            remote.folder_view.edit = Some(FolderEdit::default());
        }
    });
    let taken = remote.folders.clone().unwrap_or_default();
    let Some(edit) = remote.folder_view.edit.as_mut() else { return };
    let Some(answer) = folder_edit_row(ui, edit, &taken) else { return };
    let edit = remote.folder_view.edit.take().unwrap_or_default();
    match (answer, edit.from) {
        (Some(to), Some(from)) if to != from => remote.rename_folder(&from, &to),
        (Some(path), None) => {
            // The folder above it opens to show it.
            remote.folder_view.open.extend(openecraft_core::collab::folders::ancestors(&edit.parent).map(String::from));
            remote.create_folder(&path);
        }
        _ => {}
    }
}

/// Runs a click of the pane that changes the shared project as one undo step named by its command (an
/// edit still open is committed first). When it fails nothing changes: the kept copies and the locks stay
/// for another try. Gives what a restore took over.
pub fn remote_step(session: &mut Session, remote: &mut Remote, step: RemoteStep) -> Result<Vec<String>, String> {
    let Some(sh) = &remote.shared else { return Ok(Vec::new()) };
    match step {
        RemoteStep::RestoreKept(i) => {
            let Some(k) = remote.kept.get(i) else { return Ok(Vec::new()) };
            if remote.viewer() {
                return Err(tr("You may only view this project.").to_string());
            }
            let mut what = Vec::new();
            edit_copy(session, "restore_kept_edits", |prj| {
                let targets = k.differing(prj);
                if targets.is_empty() {
                    return Err(tr("The open project already has your version").to_string());
                }
                let held: Vec<String> = locks_needed(k, prj, &targets).iter().filter_map(|t| sh.holder(*t).map(|l| sh.named(&l.user))).collect();
                if !held.is_empty() {
                    return Err(tr_fmt!("Locked by {}", held.join(", ")));
                }
                *prj = restore(prj, &k.project, &targets);
                what = targets.iter().map(|t| Remote::describe(&k.project, *t)).collect();
                Ok(())
            })?;
            Ok(what)
        }
        RemoteStep::RevertShared(t) => {
            edit_copy(session, "revert_shared_edit", |prj| {
                *prj = sh.revert(prj, &[t]);
                Ok(())
            })?;
            remote.release(vec![t]);
            Ok(Vec::new())
        }
    }
}

/// Your versions of changes the server's version replaced: of the open project
/// (`here`) to compare and take over again, otherwise of every shared project to
/// export or discard.
fn kept_section(session: &mut Session, remote: &mut Remote, ui: &mut egui::Ui, here: bool, out: &mut RemoteOut) -> Option<RemoteStep> {
    let list: Vec<usize> = if here { remote.kept_here() } else { (0..remote.kept.len()).collect() };
    if list.is_empty() {
        return None;
    }
    ui.separator();
    ui.strong(tr("Kept changes"));
    ui.weak(tr("Your versions of changes that were replaced by the version on the project server. They stay here until you discard them."));
    let mut action = None;
    for &i in list.iter().rev() {
        let k = &remote.kept[i];
        let menu = row_menu::begin(ui, ("kept", &k.time, k.revision, &k.targets));
        let what: Vec<String> = k.targets.iter().map(|t| Remote::describe(&k.project, *t)).collect();
        let reason = match k.reason {
            KeptReason::NotSaved => tr("Not saved, locked or changed by another user"),
            KeptReason::Changed => tr("Changed by another user before you got the lock"),
            KeptReason::Refused => tr("The lock was refused"),
            KeptReason::NoLock => tr("Replaced while you held no lock"),
        };
        ui.group(|ui| {
            if !here {
                ui.label(RichText::new(tr_fmt!("{} on {}", k.name, k.server)).strong());
            }
            ui.label(what.join(", "));
            ui.weak(tr_fmt!("{} – revision {}, {}", reason, k.revision, k.time));
            ui.horizontal_wrapped(|ui| {
                if let Some(sh) = remote.shared.as_ref().filter(|_| here) {
                    if ui.button(tr("Compare")).on_hover_text(tr("Shows the differences of your version to the open project; selected ones can be taken over")).offered(tr("Compare")).clicked() {
                        action = Some((i, KeptAction::Compare));
                    }
                    let differing = k.differing(&session.prj);
                    let held: Vec<String> = locks_needed(k, &session.prj, &differing).iter().filter_map(|t| sh.holder(*t).map(|l| sh.named(&l.user))).collect();
                    let hover = if differing.is_empty() {
                        tr("The open project already has your version").to_string()
                    } else if !held.is_empty() {
                        tr_fmt!("Locked by {}", held.join(", "))
                    } else {
                        tr("Replaces the current version with yours as a change you can undo; the next save stores it").to_string()
                    };
                    let can = !differing.is_empty() && held.is_empty() && !remote.viewer();
                    if ui.add_enabled(can, egui::Button::new(tr("Take over again"))).on_hover_text(&hover).offered(tr("Take over again")).refused(&hover).clicked() {
                        action = Some((i, KeptAction::TakeOver));
                    }
                }
                if ui.button(tr("Export…")).on_hover_text(tr("Saves your version of the whole project as a project file")).offered(tr("Export…")).clicked() {
                    action = Some((i, KeptAction::Export));
                }
                if icons::text_button(ui, Icon::Delete, tr("Discard")).on_hover_text(tr("Deletes this copy of your changes for good")).clicked() {
                    action = Some((i, KeptAction::Discard));
                }
            });
        });
        menu.end(ui);
    }
    let (i, action) = action?;
    match action {
        KeptAction::TakeOver => return Some(RemoteStep::RestoreKept(i)),
        KeptAction::Discard => remote.discard_kept(i, session),
        KeptAction::Compare | KeptAction::Export => out.kept = Some((action, Box::new(remote.kept[i].clone()))),
    }
    None
}

fn my_locks(remote: &Remote) -> Vec<Target> {
    let Some(sh) = &remote.shared else { return Vec::new() };
    sh.locks.iter().filter(|l| l.session == sh.session.session).map(|l| l.target).collect()
}

/// Gives the click that changes the project, run after drawing.
fn shared_section(session: &mut Session, remote: &mut Remote, autosave: &mut Settings, backup: Option<&(u64, String)>, ui: &mut egui::Ui, out: &mut RemoteOut) -> Option<RemoteStep> {
    let Some(sh) = &remote.shared else { return None };
    ui.label(RichText::new(tr_fmt!("Shared project {} – revision {}, user {}", sh.name, sh.revision, sh.session.user)).strong());
    if remote.viewer() && remote.may(ProjectRight::Review) {
        ui.colored_label(crate::style::lock(), tr("You may review this project: comments, markup and approvals, no other changes."));
    } else if remote.viewer() {
        ui.colored_label(crate::style::lock(), tr("You may only view this project."));
    }
    let mine = my_locks(remote);
    let others: Vec<(Target, String)> = sh.locks.iter().filter(|l| l.session != sh.session.session).map(|l| (l.target, sh.named(&l.user))).collect();
    let people: Vec<Present> = sh.others().cloned().collect();
    let page_id = session.prj.pages.get(session.page).map(|p| p.id);
    connection_state(session, remote, autosave, backup, ui, out);
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if icons::text_button(ui, Icon::Save, tr("Save")).clicked() {
            out.save = Some(Vec::new());
        }
        if ui.add_enabled(!mine.is_empty(), egui::Button::new(tr("Save and release all locks"))).clicked() {
            out.save = Some(mine.clone());
        }
        if let Some(id) = page_id {
            if !mine.contains(&Target::Page(id)) && ui.button(tr("Lock current page")).clicked() {
                remote.lock(vec![Target::Page(id)]);
            }
        }
        if !mine.contains(&Target::Project)
            && ui.button(tr("Lock project data")).on_hover_text(tr("Page list, devices, parts, panel layout and settings")).clicked()
        {
            remote.lock(vec![Target::Project]);
        }
    });
    ui.add_space(4.0);
    ui.strong(tr("My locks"));
    if mine.is_empty() {
        ui.weak(tr("None – editing a page or the project data locks it."));
    }
    let mut revert = None;
    for t in &mine {
        let menu = row_menu::begin(ui, ("lock", t));
        ui.horizontal(|ui| {
            ui.label(format!("✏ {}", Remote::describe(&session.prj, *t)));
            if ui.small_button(tr("Save and release")).offered(tr("Save and release")).clicked() {
                out.save = Some(vec![*t]);
            }
            if ui.small_button(tr("Release without saving")).on_hover_text(tr("Your unsaved changes of it are taken back")).offered(tr("Release without saving")).clicked() {
                revert = Some(*t);
            }
        });
        menu.end(ui);
    }
    // The lock is released once its changes are taken back.
    let mut step = revert.map(RemoteStep::RevertShared);
    ui.add_space(4.0);
    ui.strong(tr("Also in this project"));
    if people.is_empty() {
        ui.weak(tr("Nobody"));
    }
    for p in &people {
        ui.label(openecraft_core::collab::named(&people, &p.user));
    }
    ui.add_space(4.0);
    ui.strong(tr("Locked by other users"));
    if others.is_empty() {
        ui.weak(tr("None"));
    }
    for (t, user) in &others {
        ui.label(format!("🔒 {} – {}", Remote::describe(&session.prj, *t), user));
    }
    step = step.or(kept_section(session, remote, ui, true, out));
    if remote.may(ProjectRight::ManageAccess) && !remote.rights.is_empty() {
        ui.separator();
        access_section(remote, ui);
    }
    ui.separator();
    let mut close = false;
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("Properties…")).on_hover_text(tr("The properties of the open project; changing them locks the project data")).clicked() {
            out.show_project = true;
        }
        if ui.button(tr("Copy project…")).on_hover_text(tr("Creates a new project on the server from the saved state of this one; you set its name and properties first")).clicked() {
            if let Some(name) = remote.shared.as_ref().map(|sh| sh.name.clone()) {
                remote.show_properties(&name, true);
            }
        }
        close = ui.button(tr("Close shared project")).on_hover_text(tr("Releases all locks; the project stays open as a local copy")).clicked();
    });
    if close {
        out.work_locally = true;
        return None;
    }
    step
}

/// Whether the changes of the shared project are on the server.
pub fn save_state(session: &Session, remote: &Remote) -> State {
    let partial = remote.unconfirmed == Some(session.history.state());
    State::of(remote.link, remote.saving(), remote.save_error.is_some(), partial, session.dirty())
}

/// The state of the save as a sentence, with what the automatic save (`auto`) does about it.
pub fn save_state_text(session: &Session, remote: &Remote, auto: &Settings) -> String {
    save_state(session, remote).text(remote.save_error.as_deref(), auto.enabled.then_some(auto.secs))
}

/// The setting of the automatic save to the project server.
pub fn server_autosave_setting(s: &mut crate::server_save::Settings, ui: &mut egui::Ui) {
    use crate::server_save::{MAX_SECS, MIN_SECS};
    ui.checkbox(&mut s.enabled, tr("Save shared projects to the project server automatically"))
        .on_hover_text(tr("Finished changes of a project opened from the project server are saved to it by themselves; input under way is saved once it is finished. Locks are kept. Save (Ctrl+S) still saves at once."));
    ui.horizontal(|ui| {
        ui.label(tr("Interval"));
        ui.add_enabled(s.enabled, egui::DragValue::new(&mut s.secs).range(MIN_SECS..=MAX_SECS).clamp_existing_to_range(false).suffix(" s"))
            .on_hover_text(tr("Seconds from a change to its automatic save (10 to 600)"));
    });
}

/// The state of the connection and, apart from it, whether the local changes are
/// saved on the server; ways on when the session cannot go on by itself.
fn connection_state(session: &Session, remote: &mut Remote, autosave: &mut Settings, backup: Option<&(u64, String)>, ui: &mut egui::Ui, out: &mut RemoteOut) {
    let c = crate::style::colors(ui.visuals().dark_mode);
    let (color, text) = match remote.link {
        Link::Online => (c.ok, tr("Connected to the project server").to_string()),
        Link::Offline => (c.error, tr("Connection lost: the server does not answer. It is tried again every 15 s; your changes stay here.").to_string()),
        Link::Ended => (c.warning, tr("The project session has ended (it expired or the server restarted). The project is opened again with your sign-in; your changes are kept.").to_string()),
        Link::SignedOut => (c.error, tr("Your sign-in to the project server is no longer valid. Sign in again in the Project server pane; your changes are kept.").to_string()),
        Link::Refused => (c.error, tr("The project server does not open this project again. Try again, or keep working on a local copy.").to_string()),
    };
    ui.colored_label(color, text);
    let state = save_state(session, remote);
    let color = match state {
        State::Saved | State::Saving => ui.visuals().weak_text_color(),
        State::Pending | State::Partial => c.warning,
        State::Offline | State::Failed => c.error,
    };
    ui.colored_label(color, save_state_text(session, remote, autosave));
    match &remote.last_saved {
        Some(time) => ui.weak(tr_fmt!("Last save confirmed by the project server: {}", time)),
        None => ui.weak(tr("The project server has confirmed no save of this session yet")),
    };
    // During an outage: whether the changes are in the local recovery copy. Only
    // a copy that was written is claimed.
    if matches!(state, State::Offline | State::Failed) {
        let now = session.history.state();
        match backup {
            Some((written, time)) if *written == now => ui.weak(tr_fmt!("Local recovery copy with these changes written: {}", time)),
            Some((_, time)) => ui.colored_label(c.warning, tr_fmt!("The local recovery copy is of {}: your latest changes are not in it yet", time)),
            None => ui.colored_label(c.warning, tr("No local recovery copy of these changes has been written yet")),
        };
    }
    server_autosave_setting(autosave, ui);
    if remote.online() {
        return;
    }
    let mut local = false;
    ui.horizontal_wrapped(|ui| {
        if remote.link != Link::SignedOut && icons::text_button(ui, Icon::Rotate, tr("Try again now")).clicked() {
            remote.retry();
        }
        local = ui.button(tr("Keep working on a local copy")).on_hover_text(tr("Ends the shared session; the project with your changes stays open as a local recovery copy, Save saves it to a file")).clicked();
    });
    if local {
        out.work_locally = true;
    }
}

/// Who may use the open project: grants of roles to users and groups (with
/// wildcards; directory groups as `directory:group`), for project managers.
fn access_section(remote: &mut Remote, ui: &mut egui::Ui) {
    ui.strong(tr("Project access"));
    let busy = remote.busy();
    let Some(access) = &mut remote.access else {
        if ui.add_enabled(!busy, egui::Button::new(tr("Show who may use the project"))).clicked() {
            remote.load_access();
        }
        return;
    };
    let mut remove = None;
    let cols = [
        Column::new("kind", tr("User / group")),
        Column::new("name", tr("Name")),
        Column::new("role", tr("Role")),
        Column::new("deny", tr("Deny")).fixed(48.0),
        Column::new("actions", "").fixed(32.0),
    ];
    let mut table = Table::new(ui, "project_access", &cols).max_height(240.0);
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => access.grants.iter().take(500).map(|g| if matches!(g.subject, Subject::Group(_)) { tr("Group") } else { tr("User") }).collect(),
                1 => access.grants.iter().take(500).map(|g| g.subject.name()).collect(),
                2 => access.grants.iter().take(500).map(|g| g.role.as_str()).collect(),
                _ => Vec::new(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, access.grants.iter().map(|g| if matches!(g.subject, Subject::Group(_)) { tr("Group") } else { tr("User") })),
            1 => table.fit_content(ui, col, access.grants.iter().map(|g| g.subject.name())),
            2 => table.fit_content(ui, col, access.grants.iter().map(|g| g.role.as_str())),
            _ => {}
        }
    }
    let mut order: Vec<usize> = (0..access.grants.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => if matches!(access.grants[i].subject, Subject::Group(_)) { tr("Group") } else { tr("User") },
                1 => access.grants[i].subject.name(),
                2 => access.grants[i].role.as_str(),
                _ => "",
            };
            sort.compare(cell(a), cell(b))
        });
    }
    table.hold_order(ui, &mut order);
    table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
        let i = order[row.index()];
        let g = &mut access.grants[i];
        let menu = row_menu::begin(row_ui, ("grant", row_menu::content(g)));
        let group = matches!(g.subject, Subject::Group(_));
        let mut kind = group;
        row.col(|ui| {
            let w = ui.available_width().max(40.0);
            egui::ComboBox::from_id_salt(("grant_kind", i)).width(w).selected_text(if group { tr("Group") } else { tr("User") }).show_ui(ui, |ui| {
                ui.selectable_value(&mut kind, false, tr("User"));
                ui.selectable_value(&mut kind, true, tr("Group"));
            });
        });
        let mut name = g.subject.name().to_string();
        row.col(|ui| {
            ui.push_id(i, |ui| {
                let w = ui.available_width().max(40.0);
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut name, w).hint_text(tr("e.g. corp:Engineering")));
            });
        });
        g.subject = if kind { Subject::Group(name) } else { Subject::User(name) };
        row.col(|ui| {
            let w = ui.available_width().max(40.0);
            egui::ComboBox::from_id_salt(("grant_role", i)).width(w).selected_text(g.role.as_str()).show_ui(ui, |ui| {
                for r in &access.roles {
                    ui.selectable_value(&mut g.role, r.clone(), r.as_str());
                }
            });
        });
        row.col(|ui| {
            ui.push_id(i, |ui| {
                ui.checkbox(&mut g.deny, "").on_hover_text(tr("Takes the rights of the role away, whatever other grants give"));
            });
        });
        row.col(|ui| {
            if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                remove = Some(i);
            }
        });
        menu.end_at(row_ui, &[row.response().rect]);
    });
    if let Some(i) = remove {
        access.grants.remove(i);
    }
    let role = access.roles.first().cloned().unwrap_or_default();
    let mut save = None;
    let mut reload = false;
    ui.horizontal(|ui| {
        if ui.button(tr("Add user")).clicked() {
            access.grants.push(Grant::new(Subject::User(String::new()), &role, ""));
        }
        if ui.button(tr("Add group")).clicked() {
            access.grants.push(Grant::new(Subject::Group(String::new()), &role, ""));
        }
        let complete = access.grants.iter().all(|g| !g.subject.name().trim().is_empty() && !g.role.is_empty());
        if ui.add_enabled(complete && !busy, egui::Button::new(tr("Save access"))).clicked() {
            save = Some(access.grants.clone());
        }
        reload = ui.add_enabled_ui(!busy, |ui| icons::text_button(ui, Icon::Rotate, tr("Reload"))).inner.clicked();
    });
    if let Some(grants) = save {
        remote.save_access(&grants);
    }
    if reload {
        remote.access = None;
        remote.load_access();
    }
}

/// What of the pages may not be edited, by their ids: those another user has locked, and what working sections keep.
#[derive(Default)]
pub struct PageLimits<'a> {
    /// The shared project, whose locks the pages show.
    pub shared: Option<&'a Shared>,
    /// What working sections keep off the project.
    pub sections: Vec<Arc<ReadOnly>>,
}

impl PageLimits<'_> {
    /// The other user holding the lock of the page.
    fn holder(&self, id: u64) -> Option<&str> {
        Some(self.shared?.holder(Target::Page(id))?.user.as_str())
    }

    /// Why nothing may be drawn on the page because of working sections.
    fn outside(&self, id: u64) -> Option<String> {
        self.sections.iter().find_map(|l| l.page(id).map(String::from))
    }

    /// Why the page is read only here: another user has locked it, or working sections keep it.
    pub fn read_only(&self, id: u64) -> Option<String> {
        self.holder(id).map(|user| tr_fmt!("Locked by {} – read only", self.shared.map_or_else(|| user.to_string(), |sh| sh.named(user)))).or_else(|| self.outside(id))
    }

    /// The page may not be deleted: another user has locked it, or working sections keep something on it.
    pub fn keeps(&self, id: u64) -> bool {
        self.holder(id).is_some() || self.sections.iter().any(|l| l.keeps(id))
    }
}

/// Why the judges of `sections` refuse what `ask` asks each of them about, for the lists beside the pages.
pub fn kept<'a>(sections: &'a [Arc<ReadOnly>], ask: impl Fn(&'a ReadOnly) -> Option<&'a str>) -> Option<&'a str> {
    sections.iter().find_map(|l| ask(l))
}

/// Answers of `sections` that take more than a look, by what was asked: kept while the project, its analysis and the
/// sections stay the same, so that a pane asks once and not in every frame.
#[derive(Default)]
pub struct Answers {
    state: (u64, u64),
    sections: Vec<Arc<ReadOnly>>,
    known: HashMap<String, Vec<Option<String>>>,
}

impl Answers {
    /// What `ask` tells about `key`.
    pub fn of(&mut self, session: &Session, sections: &[Arc<ReadOnly>], key: &str, ask: impl FnOnce() -> Vec<Option<String>>) -> &[Option<String>] {
        let state = (session.prj.generation(), session.analysis.id);
        let same = self.state == state && self.sections.len() == sections.len() && self.sections.iter().zip(sections).all(|(a, b)| Arc::ptr_eq(a, b));
        if !same {
            *self = Answers { state, sections: sections.to_vec(), known: HashMap::new() };
        }
        if !self.known.contains_key(key) {
            self.known.insert(key.to_string(), ask());
        }
        &self.known[key]
    }

    /// The one answer of [`kept`] about `key`; nothing is asked without sections.
    pub fn kept(&mut self, session: &Session, sections: &[Arc<ReadOnly>], key: &str, ask: impl Fn(&ReadOnly) -> Option<&str>) -> Option<String> {
        if sections.is_empty() {
            return None;
        }
        self.of(session, sections, key, || vec![sections.iter().find_map(|l| ask(l)).map(str::to_string)])[0].clone()
    }
}

/// Why what a pane shows is read only, on top of it.
pub fn kept_note(ui: &mut egui::Ui, why: Option<&str>) {
    if let Some(why) = why {
        ui.colored_label(crate::style::lock(), format!("🔒 {why}"));
    }
}

/// Text and colour of a page's lock in the page list; a page working sections keep is marked as a locked one.
pub fn page_lock_mark(limits: &PageLimits<'_>, id: u64) -> Option<(String, egui::Color32)> {
    if let Some(user) = limits.holder(id) {
        return Some((format!("🔒 {user}"), crate::style::lock()));
    }
    if limits.outside(id).is_some() {
        return Some(("🔒".to_string(), crate::style::lock()));
    }
    limits.shared?.owns(Target::Page(id)).then(|| ("✏".to_string(), crate::style::ok()))
}

/// Context menu entries of a page in the page list: the target to lock, or to
/// save and release (true).
pub fn page_lock_menu(shared: Option<&Shared>, ui: &mut egui::Ui, id: u64) -> Option<(Target, bool)> {
    let sh = shared?;
    let target = Target::Page(id);
    if sh.owns(target) {
        ui.button(tr("Save and release page")).clicked().then_some((target, true))
    } else if sh.holder(target).is_none() {
        ui.button(tr("Lock page")).clicked().then_some((target, false))
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
