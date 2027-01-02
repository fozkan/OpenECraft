//! The dialog that gives parts a class of a classification system (roadmap F13.14). The program has no classes of its
//! own: the tree is the one the last imported BMEcat catalog brought along, or that of a file the user opens.

use super::*;
use egui::collapsing_header::CollapsingState;
use openecraft_core::parts::classes::{Class, ClassTree, PartClass};
use std::sync::Arc;

/// Most classes drawn at one place of the tree, and of a search; the search narrows them down.
pub const DRAWN: usize = 500;

pub struct ClassDialog {
    /// The numbers of the parts that get the class.
    pub parts: Vec<String>,
    /// The parts of the database and those of the project get it.
    pub database: bool,
    pub project: bool,
    /// The open project whose parts get it; the dialog goes with it. None: the parts of the database only.
    pub of: Option<u32>,
    pub find: String,
    /// The place of the chosen class in the tree.
    pub chosen: Option<usize>,
    /// The places found for a text in a tree: a search reads every class.
    found: Option<(String, Arc<ClassTree>, Vec<usize>)>,
}

impl ClassDialog {
    pub fn new(parts: Vec<String>, database: bool, project: bool) -> ClassDialog {
        ClassDialog { parts, database, project, of: None, find: String::new(), chosen: None, found: None }
    }
}

/// Gives the `parts` of the database their class.
pub fn in_database(db: &mut parts::PartsDb, parts: &[String], assign: impl Fn(&mut parts::Part)) {
    for number in parts {
        db.change(number, &assign);
    }
}

/// What the user did in the dialog.
#[derive(Clone, Debug, PartialEq)]
pub enum ClassOut {
    Nothing,
    /// Open a file with classes.
    OpenFile,
    Assign(PartClass),
    Close,
}

fn title(class: &Class) -> String {
    format!("{}   {}", class.code, class.name)
}

/// The classes at `places` with those below them.
fn branch(ui: &mut egui::Ui, tree: &ClassTree, places: &[usize], chosen: &mut Option<usize>) {
    for &i in places.iter().take(DRAWN) {
        let Some(class) = tree.at(i) else { continue };
        if class.children.is_empty() {
            ui.selectable_value(chosen, Some(i), title(class));
            continue;
        }
        let id = ui.make_persistent_id(("part_class", &class.code));
        CollapsingState::load_with_default_open(ui.ctx(), id, false)
            .show_header(ui, |ui| ui.selectable_value(chosen, Some(i), title(class)))
            .body(|ui| branch(ui, tree, &class.children, chosen));
    }
    rest(ui, places.len());
}

/// What is not drawn of `count` classes.
fn rest(ui: &mut egui::Ui, count: usize) {
    if count > DRAWN {
        ui.weak(tr_fmt!("{} more: search for a code or a name", count - DRAWN));
    }
}

pub fn class_form(ui: &mut egui::Ui, dialog: &mut ClassDialog, tree: Option<&Arc<ClassTree>>) -> ClassOut {
    let mut out = ClassOut::Nothing;
    match dialog.parts.as_slice() {
        [one] => ui.label(one),
        more => ui.label(tr_fmt!("{} parts", more.len())),
    };
    ui.horizontal(|ui| {
        if icons::text_button(ui, Icon::FolderOpen, tr("Open classes…")).on_hover_text(tr("A BMEcat catalog that brings its classification system, or a CSV list with the columns code, name and parent or level")).clicked() {
            out = ClassOut::OpenFile;
        }
        if let Some(tree) = tree {
            ui.weak(format!("{} ({})", tree.system, tree.len()));
        }
    });
    if let Some(tree) = tree {
        if ui.add(egui::TextEdit::singleline(&mut dialog.find).hint_text(tr("Search")).desired_width(f32::INFINITY)).changed() {
            dialog.chosen = None;
        }
        egui::ScrollArea::vertical().id_salt("class_tree").max_height(360.0).auto_shrink([false, false]).show(ui, |ui| {
            if dialog.find.trim().is_empty() {
                branch(ui, tree, &tree.roots, &mut dialog.chosen);
                return;
            }
            if !dialog.found.as_ref().is_some_and(|(text, of, _)| *text == dialog.find && Arc::ptr_eq(of, tree)) {
                dialog.found = Some((dialog.find.clone(), tree.clone(), tree.search(&dialog.find).collect()));
            }
            let found = dialog.found.as_ref().map_or(&[][..], |(_, _, found)| found);
            for &i in found.iter().take(DRAWN) {
                let path = tree.path(i).into_iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(" / ");
                if let Some(class) = tree.at(i) {
                    ui.selectable_value(&mut dialog.chosen, Some(i), title(class)).on_hover_text(path);
                }
            }
            rest(ui, found.len());
            if found.is_empty() {
                ui.weak(tr("(no entries)"));
            }
        });
    } else {
        ui.weak(tr("The program brings no classes: open a file with those of your classification system."));
    }
    ui.separator();
    ui.horizontal(|ui| {
        let class = dialog.chosen.and_then(|i| tree?.class(i));
        if ui.add_enabled(class.is_some(), egui::Button::new(tr("Assign"))).clicked() {
            out = class.map_or(ClassOut::Nothing, ClassOut::Assign);
        }
        if ui.button(tr("Cancel")).clicked() {
            out = ClassOut::Close;
        }
    });
    out
}
