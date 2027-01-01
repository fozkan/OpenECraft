use openecraft_i18n::{tr, tr_fmt};
use super::after_files::Need;
use super::App;
use openecraft_core::archive::{self, ArchiveOptions};
use crate::io::{self, Purpose};
use openecraft_core::model::*;
use openecraft_core::projects::{self, Batch};
use openecraft_core::{project_copy, subproject};
use openecraft_ui::io as fs;
pub(crate) use openecraft_panes::app::projects_ui::*;

impl App {
    /// Does what the Projects pane asked.
    pub(super) fn projects_asked(&mut self, ctx: &egui::Context, out: ProjectsOut) {
        for n in out.notices {
            self.notify(ctx, n);
        }
        match out.action {
            // Like a recent file: the questions about unsaved changes and an older format first.
            Some(Action::Open(path)) => self.request_replace(ctx, super::Replace::Path(path)),
            Some(Action::Goto(page, id)) => self.goto(page, id),
            Some(Action::Extract) => self.extract_subproject(ctx),
            Some(Action::Insert) => self.io.open(ctx, Purpose::Subproject),
            Some(Action::OpenArchive) => self.io.open(ctx, Purpose::Project),
            Some(Action::RestoreFrom) => self.io.open(ctx, Purpose::RestoreArchive),
            Some(Action::RestoreInto) => {
                if let (Some(r), Some(folder)) = (&mut self.projects_ui.restoring, fs::pick_folder()) {
                    r.choose(folder);
                }
            }
            Some(Action::Restore) => self.restore_archive(ctx),
            Some(Action::Archive) => {
                let st = &self.projects_ui;
                let opts = ArchiveOptions { comment: st.comment.clone(), date: fs::today(), pdf: st.pdf.then_some(openecraft_pdf::pdf::document_with), compact: st.compact, no_history: st.no_history, ..Default::default() };
                let scope = st.archive_scope;
                self.after_files(ctx, Need::Archive, move |app, ctx| app.start_archive(ctx, opts, scope));
            }
            // The projects read and copied may be open here.
            Some(Action::Scan(folders)) => self.after_files(ctx, Need::Read, move |app, _| app.scan_folders(&folders)),
            Some(Action::Batch(paths)) => self.run_batch(ctx, paths),
            Some(Action::Copy(paths)) => {
                if let Some(folder) = fs::pick_folder() {
                    self.after_files(ctx, Need::Copies, move |app, ctx| {
                        if let Some(e) = app.copy_projects(&paths, &folder) {
                            app.notify_error(ctx, tr_fmt!("Copying failed: {}", e));
                        }
                    });
                }
            }
            None => {}
        }
    }

    /// Runs the click `step` of the pane; one refused changes nothing and keeps what the pane shows.
    pub(super) fn run_projects_step(&mut self, ctx: &egui::Context, step: Step) {
        if let Some(n) = run_step(&mut self.session, &self.plugins, &mut self.projects_ui, &mut self.editor.selection, step) {
            self.notify(ctx, n);
        }
    }

    /// Reads the projects of `folders` into the database.
    pub(super) fn scan_folders(&mut self, folders: &[String]) {
        self.finish_folds();
        let st = &mut self.projects_ui;
        for folder in folders {
            let found = scan(folder, st.verify_scan);
            st.db.update_folder(folder, found);
        }
    }

    /// Copies the projects of `paths` with the scope chosen into `folder`; the log says
    /// where each went or why it was not copied.
    pub(super) fn copy_projects(&mut self, paths: &[String], folder: &str) -> Option<String> {
        self.finish_folds();
        let scope = self.projects_ui.copy_scope;
        // The copy of an archive with a PDF gets a PDF again.
        let opts = ArchiveOptions { date: fs::today(), pdf: Some(openecraft_pdf::pdf::document_with), ..Default::default() };
        let (mut log, mut failed) = (Vec::new(), None);
        for path in paths {
            // The whole path: projects of the same name in different folders are told apart.
            match openecraft_core::project_copy::copy_into(std::path::Path::new(path), std::path::Path::new(folder), scope, None, &opts, &|p| self.plugins.reports_of(p)) {
                Ok(to) => {
                    log.push(tr_fmt!("{}: copied to {}", path, to.path.display()));
                    if !to.left_out.is_empty() {
                        log.push(format!("{path}: {}", openecraft_core::store::layout::left_out_text(&to.left_out)));
                    }
                    log.extend(to.notes.iter().map(|note| format!("{path}: {note}")));
                }
                Err(e) => {
                    log.push(format!("{path}: {e}"));
                    failed.get_or_insert(format!("{path}: {e}"));
                }
            }
        }
        self.projects_ui.log = log;
        failed
    }

    fn run_batch(&mut self, ctx: &egui::Context, paths: Vec<String>) {
        let st = &mut self.projects_ui;
        let key = st.key.trim().to_string();
        let mut b = Batch::default();
        match st.op {
            BatchOp::Set => {
                let value = batch_value(&self.session.prj, &key, &st.value);
                b.set.insert(key, value);
            }
            BatchOp::Remove => b.remove.push(key),
            BatchOp::Replace => b.replace.push((key, st.value.clone(), st.with.clone())),
            BatchOp::Rename => b.rename.push((key, st.value.trim().to_string())),
        }
        let mut log = Vec::new();
        let date = fs::today();
        let by = projects::By { origin: openecraft_core::engine::Origin::Editor, author: openecraft_session::session::default_author() };
        for path in paths {
            let name = io::short_name(&path).to_string();
            // The open project is changed in the editor (one undo step), not in its file.
            if self.session.file_name.as_deref() == Some(path.as_str()) {
                match projects_step(&mut self.session, &self.plugins, Step::Batch(b.clone())) {
                    Ok(Done::Changes(c)) => log.push(tr_fmt!("{}: {} changes in the open project (not saved yet)", name, c)),
                    Ok(_) => {}
                    Err(e) => log.push(format!("{name}: {e}")),
                }
                continue;
            }
            match b.apply_on_disk(&path, &date, true, Some((openecraft_pdf::pdf::document_with, &|p: &openecraft_core::model::Project| self.plugins.reports_of(p))), &by) {
                Ok(projects::Applied { changes, entry: Some(entry), notes }) => {
                    log.push(tr_fmt!("{}: {} changes saved", name, changes.len()));
                    log.extend(notes);
                    self.projects_ui.db.upsert(entry);
                }
                Ok(_) => log.push(tr_fmt!("{}: nothing to change", name)),
                Err(e) => log.push(format!("{name}: {e}")),
            }
        }
        let n = log.len();
        self.projects_ui.log = log;
        self.notify(ctx, tr_fmt!("Project properties changed in {} projects", n));
    }

    // ------------------------------------------------------------- subprojects

    fn extract_subproject(&mut self, ctx: &egui::Context) {
        if !self.may_export(ctx) {
            return;
        }
        let st = &self.projects_ui;
        let pages: Vec<u64> = self.session.prj.pages.iter().filter(|p| st.sub_pages.contains(&p.id)).map(|p| p.id).collect();
        let date = fs::today();
        // The file first, from a copy; the project takes the pages out (the same step on it) once the file is saved.
        let mut edited = self.session.prj.clone();
        let sub = match subproject::extract(&mut edited, &st.sub_name, &st.sub_description, &pages, &date) {
            Ok(s) => s,
            Err(e) => return self.notify_error(ctx, e),
        };
        match sub.checked_json().and_then(|json| self.io.save_as(&projects::file_name(&st.sub_name, crate::io::PROJECT_EXT), (tr("OpenECraft project"), crate::io::PROJECT_EXT), &json)) {
            Ok(Some(path)) => {
                let step = Step::Extract { name: st.sub_name.clone(), description: st.sub_description.clone(), pages, date };
                if let Err(e) = projects_step(&mut self.session, &self.plugins, step) {
                    return self.notify_error(ctx, e);
                }
                self.projects_ui.sub_pages.clear();
                self.notify(ctx, tr_fmt!("Subproject saved as {}: its pages are locked until it is inserted", io::short_name(&path)));
            }
            Ok(None) => {}
            Err(e) => self.notify_error(ctx, tr_fmt!("Saving failed: {}", e)),
        }
    }

    pub(super) fn insert_subproject(&mut self, ctx: &egui::Context, loaded: &io::Loaded) {
        let result = io::read_project(&loaded.name, &loaded.bytes).and_then(|(sub, notes)| Ok((projects_step(&mut self.session, &self.plugins, Step::Insert(Box::new(sub), fs::today()))?, notes)));
        match result {
            Ok((Done::Inserted(r), notes)) => {
                self.editor.selection.clear();
                let msg = tr_fmt!("Subproject {} inserted: {} pages replaced by {}", r.name, r.pages_removed, r.pages_inserted);
                self.notify(ctx, std::iter::once(msg).chain(notes).collect::<Vec<_>>().join("\n"));
            }
            Ok(_) => {}
            Err(e) => self.notify_error(ctx, e),
        }
    }

    /// Restores the archive chosen in the pane into the folder chosen there; what it did is listed in the pane.
    pub(super) fn restore_archive(&mut self, ctx: &egui::Context) {
        let Some(r) = self.projects_ui.restoring.take_if(|r| r.ready()) else { return };
        let folder = std::path::Path::new(&r.folder);
        let own = self.session.file_name.as_deref().and_then(|f| std::path::Path::new(f).parent().map(fs_path));
        let done = if own.is_some_and(|own| own == fs_path(folder)) {
            Err(tr("The folder holds the open project: close it first or choose another folder").to_string())
        } else {
            openecraft_core::restore::restore(&r.bytes, folder, r.replace)
        };
        match done {
            Ok(done) => {
                self.notify_ok(ctx, tr_fmt!("{} restored into {}", io::short_name(&r.file), r.folder));
                self.projects_ui.messages = done.messages;
            }
            Err(e) => {
                self.projects_ui.messages = vec![e.clone()];
                self.projects_ui.restoring = Some(r);
                self.notify_error(ctx, e);
            }
        }
    }

    /// Writes an archive of the project beside the window (with the folder's files of a
    /// project folder); the file is saved once it is ready. The drawings on disk are read page
    /// by page and not kept loaded (plan 3.27, PR 9).
    fn start_archive(&mut self, ctx: &egui::Context, opts: ArchiveOptions, scope: project_copy::Scope) {
        // Those of the project too (its report definitions); asked for by the job, as an export does.
        let reports = self.plugins.report_list();
        self.session.finish_fold();
        let folder = self.session.file_name.as_deref().map(std::path::Path::new).filter(|p| openecraft_core::store::layout::is_manifest(p));
        let folder = folder.and_then(|p| openecraft_core::store::ProjectFolder::open(p).ok());
        // The files beside the project are read now: the window's saves go on while the job runs.
        let folder = match folder.map(|f| f.beside_project(&opts).map(|beside| (f, beside))).transpose() {
            Ok(folder) => folder,
            Err(e) => return self.notify(ctx, e),
        };
        let left_out = folder.as_ref().map(|(_, beside)| beside.left_out.clone()).unwrap_or_default();
        let prj: Project = (*self.session.prj).clone();
        let name = self.suggested_name(archive::ARCHIVE_EXT);
        let (title, extension) = (tr("OpenECraft project archive").to_string(), archive::ARCHIVE_EXT.to_string());
        let label = tr_fmt!("Exporting {}", name);
        self.jobs.push(crate::jobs::Job::start(label, ctx, move || {
            let reports = reports.of(&prj);
            let out = project_copy::archive_scoped(&prj, scope, &opts, reports, |opts, reports| match folder {
                Some((f, beside)) => f.archive_beside(&prj, opts, reports, beside),
                None => archive::archive_with(&prj, opts, reports),
            });
            openecraft_panes::app::files::Done::Export { name, title, extension, out: out.map(|bytes| (bytes, Vec::new())), left_out }
        }));
    }
}

/// A folder as the file system names it, to compare two.
fn fs_path(path: &std::path::Path) -> std::path::PathBuf {
    openecraft_core::fsys::resolved_path(path)
}

#[cfg(test)]
mod tests;
