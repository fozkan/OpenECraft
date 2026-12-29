//! Branches pane (roadmap 3.12): the branches of the open project folder, made, shown, reviewed, updated,
//! merged and discarded (`Session::create_branch` and the others); a merge or an update with conflicts asks for a side per
//! file.

use crate::session::Session;
use openecraft_ui::row_menu::{self, Offered};
use egui::RichText;
use openecraft_core::branch::{Conflict, Side};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Seconds the list of the branches is kept: it is read from the folder.
const LISTED: f64 = 2.0;

#[derive(Default)]
pub struct BranchesUi {
    pub open: bool,
    /// The name of a new branch as typed.
    pub new_name: String,
    /// The working section a new branch is limited to; none: the whole project.
    pub new_section: Option<String>,
    /// The branch whose merge stopped on conflicts, with them and the sides chosen.
    pub conflicts: Option<(String, Vec<Conflict>, BTreeMap<String, Side>)>,
    /// The conflicts are those of an update of the branch shown, not of a merge.
    updating: bool,
    /// The branch asked about before it is discarded.
    pub discard: Option<String>,
    /// The branch merged before that was asked to be merged again.
    pub again: Option<String>,
    /// That question was answered with yes: the merge whose conflicts are listed goes on without it.
    confirmed: bool,
    /// The branch whose merge waits for a look at the releases and sign-offs it brings, with the sides chosen and what it brings.
    pub brings: Option<(String, BTreeMap<String, Side>, Vec<String>)>,
    /// They were seen: the merge goes on.
    seen: bool,
    /// The project folder (its manifest) the conflicts, the question and the list are about.
    of: Option<PathBuf>,
    /// The branches of the folder and when they were read.
    listed: Option<(f64, Vec<String>)>,
}

impl BranchesUi {
    /// Another project is shown: what was asked about the branches of the one before is dropped.
    fn follow(&mut self, of: Option<PathBuf>) {
        if self.of != of {
            *self = BranchesUi { open: self.open, of, ..Default::default() };
        }
    }

    /// The branches of the folder at the time `now`, read again after [`LISTED`].
    fn names(&mut self, session: &Session, now: f64) -> Vec<String> {
        if let Some((_, names)) = self.listed.as_ref().filter(|(at, _)| now - *at < LISTED) {
            return names.clone();
        }
        let names = session.branch_names();
        self.listed = Some((now, names.clone()));
        names
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub struct BranchesOut {
    /// Show the branch of the name, or the project again (`Some(None)`).
    pub switch: Option<Option<String>>,
    /// Review the branch of the name in the Compare pane.
    pub review: Option<String>,
    pub notes: Vec<String>,
    pub errors: Vec<String>,
}

pub fn branches_pane(session: &mut Session, st: &mut BranchesUi, ui: &mut egui::Ui) -> BranchesOut {
    let mut out = BranchesOut::default();
    st.follow(session.branches_manifest());
    if !session.has_branches() {
        ui.label(tr("Branches need a project folder"));
        return out;
    }
    let shown = session.branch_name().map(str::to_string);
    match &shown {
        Some(name) => {
            ui.label(RichText::new(tr_fmt!("The branch {} is shown: its changes stay apart from the project", name)).strong());
            ui.horizontal(|ui| {
                if ui.button(tr("Back to the project")).clicked() {
                    out.switch = Some(None);
                }
                if ui.button(tr("Review changes")).clicked() {
                    out.review = Some(name.clone());
                }
                if ui.button(tr("Take project changes")).on_hover_text(tr("Take what the project changed since into the branch as one undo step; the branch then goes on from the project as it is")).clicked() {
                    update(session, st, name, BTreeMap::new(), &mut out);
                }
            });
        }
        None => {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut st.new_name).hint_text(tr("Name of the new branch")).desired_width(180.0));
                section_box(session, st, ui);
                let valid = openecraft_core::branch::valid_name(st.new_name.trim());
                if ui.add_enabled(valid, egui::Button::new(tr("New branch"))).on_disabled_hover_text(tr("Letters, digits, - and _")).clicked() {
                    st.listed = None;
                    let made = match &st.new_section {
                        Some(section) => session.create_subproject(st.new_name.trim(), section),
                        None => session.create_branch(st.new_name.trim()),
                    };
                    match made {
                        Ok(()) => (st.new_name, st.new_section) = Default::default(),
                        Err(e) => out.errors.push(e),
                    }
                }
            });
        }
    }
    ui.separator();
    let names = st.names(session, ui.input(|i| i.time));
    if names.is_empty() {
        ui.weak(tr("No branches yet"));
    }
    egui::Grid::new("branches").striped(true).show(ui, |ui| {
        for name in &names {
            let menu = row_menu::begin(ui, name);
            let current = shown.as_deref() == Some(name.as_str());
            ui.label(if current { RichText::new(name).strong() } else { RichText::new(name) });
            ui.add_enabled_ui(!current, |ui| {
                if ui.button(tr("Show")).on_hover_text(tr("Edit the branch; the project waits unchanged")).offered(tr("Show")).clicked() {
                    out.switch = Some(Some(name.clone()));
                }
            });
            if ui.button(tr("Review changes")).on_hover_text(tr("Shows the branch and compares it with its start; to merge it, go back to the project")).offered(tr("Review changes")).clicked() {
                out.review = Some(name.clone());
            }
            ui.add_enabled_ui(shown.is_none(), |ui| {
                if ui.button(tr("Merge")).on_hover_text(tr("Take the branch's changes into the project as one undo step")).offered(tr("Merge")).clicked() {
                    ask_merge(session, st, name, &mut out);
                }
            });
            ui.add_enabled_ui(!current, |ui| {
                if ui.button(tr("Discard")).offered(tr("Discard")).clicked() {
                    st.discard = Some(name.clone());
                }
            });
            ui.end_row();
            menu.end(ui);
        }
    });
    held(session, shown.is_none(), ui, &mut out);
    discard(session, st, ui, &mut out);
    again(session, st, ui, &mut out);
    seen(session, st, ui, &mut out);
    conflicts(session, st, ui, &mut out);
    out
}

/// The working section a new branch is limited to, for a project that has some.
fn section_box(session: &Session, st: &mut BranchesUi, ui: &mut egui::Ui) {
    let sections = || openecraft_core::working_sections::all(&session.prj);
    st.new_section = st.new_section.take().filter(|name| sections().any(|d| d.name == *name));
    if sections().next().is_none() {
        return;
    }
    let title = |d: &openecraft_core::forms::ViewDef| if d.title.is_empty() { d.name.clone() } else { d.title.to_string() };
    let shown = sections().find(|d| Some(&d.name) == st.new_section.as_ref()).map_or_else(|| tr("Whole project").to_string(), title);
    let list = egui::ComboBox::from_id_salt("branch_section").selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(&mut st.new_section, None, tr("Whole project"));
        for d in sections() {
            ui.selectable_value(&mut st.new_section, Some(d.name.clone()), title(d));
        }
    });
    list.response.on_hover_text(tr("Working section the branch is limited to: it changes nothing else, and the project leaves the section as it is until the branch is merged or the section released"));
}

/// The working sections that branches hold, each with a button to give it back.
fn held(session: &mut Session, on_project: bool, ui: &mut egui::Ui, out: &mut BranchesOut) {
    let held: Vec<(String, String)> = session.prj.held_sections().map(|h| (h.section.clone(), h.branch.clone())).collect();
    for (section, branch) in held {
        let menu = row_menu::begin(ui, (&section, &branch));
        ui.horizontal(|ui| {
            ui.label(tr_fmt!("The branch {} holds the working section {}", branch, section));
            let release = ui.add_enabled(on_project, egui::Button::new(tr("Release section")));
            if release.on_hover_text(tr("Gives back a working section that a branch holds, without merging it: the project may change it again, the branch stays")).offered(tr("Release section")).clicked() {
                if let Err(e) = session.release_section(&branch) {
                    out.errors.push(e);
                }
            }
        });
        menu.end(ui);
    }
}

/// Merges the branch, after a question when it was merged before.
fn ask_merge(session: &mut Session, st: &mut BranchesUi, name: &str, out: &mut BranchesOut) {
    (st.again, st.confirmed) = (None, false);
    if !asked_again(session, st, name) {
        merge(session, st, name, BTreeMap::new(), out);
    }
}

/// Whether the question of a branch merged before is asked now (also by another program, while its conflicts were listed).
fn asked_again(session: &Session, st: &mut BranchesUi, name: &str) -> bool {
    let ask = !st.confirmed && session.read_branch(name).is_ok_and(|b| b.merged);
    if ask {
        (st.again, st.conflicts) = (Some(name.to_string()), None);
    }
    ask
}

/// Whether the merge waits for a look at the releases and sign-offs the branch brings.
fn brings(session: &Session, st: &mut BranchesUi, name: &str, take: &BTreeMap<String, Side>) -> bool {
    if std::mem::take(&mut st.seen) {
        return false;
    }
    let list = session.merge_brings(name, take);
    let wait = !list.is_empty();
    if wait {
        (st.brings, st.conflicts) = (Some((name.to_string(), take.clone(), list)), None);
    }
    wait
}

/// Asks before a merge that brings releases or sign-offs, and names them.
fn seen(session: &mut Session, st: &mut BranchesUi, ui: &mut egui::Ui, out: &mut BranchesOut) {
    let Some((name, take, list)) = st.brings.clone() else { return };
    ui.separator();
    ui.label(RichText::new(tr_fmt!("The branch {} brings releases or sign-offs. Another program may have written its files: check who made them", name)).strong().color(crate::style::error()));
    for line in &list {
        ui.label(line);
    }
    ui.horizontal(|ui| {
        if ui.button(tr("Merge with these sign-offs")).clicked() {
            (st.brings, st.seen) = (None, true);
            merge(session, st, &name, take, out);
        }
        if ui.button(tr("Cancel")).clicked() {
            (st.brings, st.confirmed) = (None, false);
        }
    });
}

fn merge(session: &mut Session, st: &mut BranchesUi, name: &str, take: BTreeMap<String, Side>, out: &mut BranchesOut) {
    if brings(session, st, name, &take) {
        return;
    }
    let merged = session.merge_branch(name, &take, st.confirmed);
    show_merged(merged, st, name, take, out);
}

/// Takes what the project changed since into the branch shown, `name`.
fn update(session: &mut Session, st: &mut BranchesUi, name: &str, take: BTreeMap<String, Side>, out: &mut BranchesOut) {
    let updated = session.update_branch(&take);
    show_updated(updated, st, name, take, out);
}

fn show_updated(updated: Result<bool, Vec<Conflict>>, st: &mut BranchesUi, name: &str, take: BTreeMap<String, Side>, out: &mut BranchesOut) {
    let note = match updated {
        Ok(true) => tr_fmt!("The branch {} has the changes of the project", name),
        Ok(false) => tr_fmt!("The project has no changes that the branch {} lacks", name),
        Err(list) => return show_stopped(list, st, name, take, true, out),
    };
    st.conflicts = None;
    out.notes.push(note);
}

/// Updates with the sides `take` chosen for the conflicts `list`, as [`merge_listed`] merges.
fn update_listed(session: &mut Session, st: &mut BranchesUi, name: &str, list: &[Conflict], take: BTreeMap<String, Side>, out: &mut BranchesOut) {
    match session.update_branch(&BTreeMap::new()) {
        Err(now) if now == list => update(session, st, name, take, out),
        updated => show_updated(updated, st, name, take, out),
    }
}

/// Merges with the sides `take` chosen for the conflicts `list`. Conflicts that came since then are shown first: a side
/// goes for a whole file.
fn merge_listed(session: &mut Session, st: &mut BranchesUi, name: &str, list: &[Conflict], take: BTreeMap<String, Side>, out: &mut BranchesOut) {
    if asked_again(session, st, name) || brings(session, st, name, &take) {
        return;
    }
    match session.merge_branch(name, &BTreeMap::new(), st.confirmed) {
        Err(now) if now == list => merge(session, st, name, take, out),
        merged => show_merged(merged, st, name, take, out),
    }
}

fn show_merged(merged: Result<(), Vec<Conflict>>, st: &mut BranchesUi, name: &str, take: BTreeMap<String, Side>, out: &mut BranchesOut) {
    match merged {
        Ok(()) => {
            st.conflicts = None;
            out.notes.push(tr_fmt!("The branch {} was merged into the project", name));
        }
        Err(list) => show_stopped(list, st, name, take, false, out),
    }
}

/// Lists the conflicts that stopped a merge or (`updating`) an update.
fn show_stopped(list: Vec<Conflict>, st: &mut BranchesUi, name: &str, take: BTreeMap<String, Side>, updating: bool, out: &mut BranchesOut) {
    // A conflict without a file is a refusal.
    if list.iter().any(|c| c.file.is_empty()) {
        out.errors.extend(list.into_iter().map(|c| c.place));
    } else {
        (st.conflicts, st.updating) = (Some((name.to_string(), list, take)), updating);
    }
}

/// Asks before a branch goes: nothing brings it back.
fn discard(session: &mut Session, st: &mut BranchesUi, ui: &mut egui::Ui, out: &mut BranchesOut) {
    let Some(name) = st.discard.clone() else { return };
    ui.separator();
    ui.label(RichText::new(tr_fmt!("Discard the branch {} with its changes? This cannot be undone.", name)).strong());
    ui.horizontal(|ui| {
        if ui.button(tr("Discard")).clicked() {
            st.listed = None;
            match session.discard_branch(&name) {
                Ok(()) => out.notes.push(tr_fmt!("The branch {} was discarded", name)),
                Err(e) => out.errors.push(e),
            }
            st.discard = None;
        }
        if ui.button(tr("Cancel")).clicked() {
            st.discard = None;
        }
    });
}

/// Asks before a branch is merged a second time: it brings back what the project took back since.
fn again(session: &mut Session, st: &mut BranchesUi, ui: &mut egui::Ui, out: &mut BranchesOut) {
    let Some(name) = st.again.clone() else { return };
    ui.separator();
    ui.label(RichText::new(openecraft_core::branch::merged_before(&name)).strong());
    ui.horizontal(|ui| {
        if ui.button(tr("Merge again")).clicked() {
            (st.again, st.confirmed) = (None, true);
            merge(session, st, &name, BTreeMap::new(), out);
        }
        if ui.button(tr("Cancel")).clicked() {
            st.again = None;
        }
    });
}

/// The conflicts of a merge or an update, a side to take per file.
fn conflicts(session: &mut Session, st: &mut BranchesUi, ui: &mut egui::Ui, out: &mut BranchesOut) {
    let Some((name, list, take)) = &mut st.conflicts else { return };
    // Those of an update wait while another branch or the project is shown.
    if st.updating && session.branch_name() != Some(name.as_str()) {
        return;
    }
    ui.separator();
    ui.label(RichText::new(tr_fmt!("The branch {} and the project changed the same values", name)).strong());
    let mut files: Vec<&String> = list.iter().map(|c| &c.file).collect();
    files.dedup();
    for file in files {
        ui.horizontal(|ui| {
            let places: Vec<&str> = list.iter().filter(|c| &c.file == file).map(|c| c.place.as_str()).collect();
            ui.label(file).on_hover_text(places.join("\n"));
            let side = take.entry(file.clone()).or_insert(Side::Ours);
            ui.radio_value(side, Side::Ours, tr("Keep the project's"));
            ui.radio_value(side, Side::Theirs, tr("Take the branch's"));
        });
    }
    let (name, list, take) = (name.clone(), list.clone(), take.clone());
    ui.horizontal(|ui| {
        if st.updating {
            if ui.button(tr("Take with these sides")).clicked() {
                update_listed(session, st, &name, &list, take, out);
            }
        } else if ui.button(tr("Merge")).clicked() {
            merge_listed(session, st, &name, &list, take, out);
        }
        if ui.button(tr("Cancel")).clicked() {
            st.conflicts = None;
        }
    });
}

#[cfg(test)]
mod tests;
