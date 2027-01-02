use super::edit_step as step;
use super::files::Done;
use super::*;
use crate::jobs::Job;
use openecraft_core::model::parts_import_scheme::{schemes, PartsImportScheme};
use openecraft_core::parts::classes::{ClassTree, PartClass};
pub(crate) use openecraft_panes::app::part_classes_ui::*;

impl App {
    /// Opens the dialog for `parts` of the database and of the project in front, which it keeps whichever is in front later.
    pub(super) fn choose_class(&mut self, parts: Vec<String>, database: bool, project: bool) {
        let mut dialog = ClassDialog::new(parts, database, project);
        dialog.of = project.then_some(self.current);
        self.part_classes = Some(Box::new(dialog));
    }

    /// The dialog that chooses the class of parts.
    pub(super) fn part_classes_window(&mut self, ctx: &egui::Context) {
        let of = self.part_classes.as_ref().and_then(|d| d.of).unwrap_or(self.current);
        if self.session_of(of).is_none() {
            self.part_classes = None;
        }
        let Some(dialog) = &mut self.part_classes else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Class of the parts"), "part_classes", None);
        let mut open = true;
        let mut out = ClassOut::Nothing;
        window.open(&mut open).default_width(460.0).show(ctx, |ui| out = class_form(ui, dialog, self.class_tree.as_ref()));
        match out {
            ClassOut::OpenFile => self.io.open(ctx, Purpose::Classes),
            ClassOut::Assign(class) => {
                open = false;
                if let Some(dialog) = self.part_classes.take() {
                    self.with_project(of, |app| app.assign_class(ctx, &dialog, &class));
                }
            }
            ClassOut::Close => open = false,
            ClassOut::Nothing => {}
        }
        if !open || esc {
            self.part_classes = None;
        }
    }

    /// Gives the parts of the dialog their class and, by the import scheme for their supplier, the product group.
    pub(super) fn assign_class(&mut self, ctx: &egui::Context, dialog: &ClassDialog, class: &PartClass) {
        let all: Vec<PartsImportScheme> = schemes(&self.session.prj).into_iter().cloned().collect();
        let tree = self.class_tree.clone();
        let assign = |part: &mut parts::Part| {
            let scheme = PartsImportScheme::for_supplier(&all, &part.supplier);
            parts::parts_import::assign_class(part, class.clone(), tree.as_deref(), scheme);
        };
        if dialog.project && dialog.parts.iter().any(|n| self.session.prj.parts.iter().any(|p| p.number == *n)) {
            let assigned = step(&mut self.session, "set_part_class", |prj| {
                for number in &dialog.parts {
                    if let Some(part) = parts::part_to_edit(prj, number) {
                        assign(part);
                    }
                }
                Ok(())
            });
            if let Err(e) = assigned {
                return self.notify_error(ctx, e);
            }
        }
        if dialog.database {
            in_database(&mut self.parts_db, &dialog.parts, assign);
        }
        self.notify(ctx, tr_fmt!("Class {} assigned to {} parts", class.code, dialog.parts.len()));
    }

    /// Reads a file of classes on another thread.
    pub(super) fn read_classes(&mut self, ctx: &egui::Context, bytes: Vec<u8>) {
        self.jobs.push(Job::start(tr("Reading the classes").to_string(), ctx, move || Done::Classes(ClassTree::from_text(&openecraft_edz::decode_text(&bytes)))));
    }

    /// The dialog chooses from the classes of `tree`; a place chosen in the tree before is none of it.
    pub(super) fn set_classes(&mut self, tree: ClassTree) {
        self.class_tree = Some(std::sync::Arc::new(tree));
        if let Some(dialog) = &mut self.part_classes {
            dialog.chosen = None;
        }
    }

    /// The classes of the file opened are those to choose from.
    pub(super) fn classes_read(&mut self, ctx: &egui::Context, read: Result<ClassTree, String>) {
        match read {
            Ok(tree) => self.set_classes(tree),
            Err(e) => self.notify_error(ctx, tr_fmt!("The classes cannot be read: {}", e)),
        }
    }
}

#[cfg(test)]
mod tests;
