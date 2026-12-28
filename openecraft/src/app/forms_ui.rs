use openecraft_i18n::{tr, tr_fmt};
use super::App;
use openecraft_core::dxf::Guides;
use openecraft_core::forms::{self, FormLibrary};
use openecraft_core::model::Project;
use openecraft_core::title_block_svg;
use crate::io::Purpose;
pub(crate) use openecraft_panes::app::forms_ui::*;

impl App {
    /// Does what the Forms pane asked.
    pub(super) fn forms_asked(&mut self, ctx: &egui::Context, out: FormsOut) {
        for e in out.errors.into_iter().chain(out.templates.errors) {
            self.notify_error(ctx, e);
        }
        self.typed_into(ctx, out.typed.0, out.typed.1);
        if let Some(n) = out.templates.notice {
            self.notify(ctx, n);
        }
        if let Some(t) = out.templates.insert {
            self.insert_template(ctx, &t);
        }
        if let Some(a) = out.templates.action {
            self.template_action(ctx, a);
        }
        if std::mem::take(&mut self.forms_ui.choose_picture) {
            self.io.open(ctx, Purpose::FormImage);
        }
        if let Some(dwg) = out.export_drawing {
            self.export_title_block_drawing(ctx, dwg);
        }
        if let Some((drawn, replace)) = out.drawn {
            self.add_drawn_title_block(ctx, drawn, replace);
        }
        match out.action {
            Some(Action::LoadCompany) => self.parts_ui.server.library(ctx, openecraft_parts::api::FORMS_LIBRARY),
            Some(Action::PublishCompany) if self.may_export(ctx) => {
                let json = serde_json::to_string(&FormLibrary::of(&self.session.prj)).unwrap_or_default();
                self.parts_ui.server.save_library(ctx, openecraft_parts::api::FORMS_LIBRARY, &json);
            }
            Some(Action::PublishCompany) | None => {}
            // The pane asks for the pictures and guides first (`FormsOut::export_drawing`).
            Some(Action::ExportDrawing { dwg }) => self.forms_ui.export_ask = Some(dwg),
            Some(Action::ExportSvg) => {
                let form = forms::find(&self.session.prj, &self.forms_ui.form).into_owned();
                let name = format!("{}.svg", openecraft_panes::app::symbol_editor::drawing_stem(&form.name));
                self.export(ctx, name, (tr("SVG drawing"), "svg"), title_block_svg::title_block_svg(&form.name, &form.items));
            }
            Some(Action::Import) => self.io.open(ctx, Purpose::Forms),
            Some(Action::Export) => {
                let lib = FormLibrary::of(&self.session.prj);
                let json = serde_json::to_string_pretty(&lib).unwrap_or_default();
                self.export(ctx, "title_blocks.json".into(), (tr("OpenECraft title blocks"), "json"), json);
            }
        }
    }

    /// Exports the title block shown as a drawing, its pictures as chosen in the dialog of the symbols.
    fn export_title_block_drawing(&mut self, ctx: &egui::Context, dwg: bool) {
        let form = forms::find(&self.session.prj, &self.forms_ui.form).into_owned();
        // The guides are those of the open page.
        let prj = Project::clone(&self.session.prj);
        let guides = Some(Guides { prj: &prj, page: self.session.page, frame: self.shell.drawing_export.frame, grid: self.shell.drawing_export.grid });
        // A name such as "Motor 3/4" is no file name.
        let stem: String = form.name.trim().chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
        let (inside, style) = (self.shell.drawing_export.pictures_inside, self.shell.drawing_export.style());
        let (filter, ext) = if dwg { (tr("DWG drawing"), "dwg") } else { (tr("DXF drawing"), "dxf") };
        self.export_with_files(ctx, format!("{stem}.{ext}"), (filter, ext), |stem, taken| {
            let pictures = if inside { Vec::new() } else { openecraft_core::dxf::title_block_pictures(&form.items, stem, taken) };
            let content = if dwg {
                openecraft_dwg::dwg::title_block_dwg(&form.items, &pictures, guides)?
            } else {
                openecraft_dwg::dwg::title_block_dxf_2004(&form.items, &pictures, guides, style)?.into_bytes()
            };
            Ok(crate::io::FileSet { content, beside: pictures.into_iter().map(|f| (f.name, f.bytes)).collect() })
        });
    }

    /// Imports the DXF, DWG or SVG drawing `bytes` of the file `file`, an export changed in a CAD program, as a new title block
    /// and shows it.
    pub(super) fn import_title_block_drawing(&mut self, ctx: &egui::Context, file: &str, bytes: &[u8]) {
        use openecraft_dwg::dwg;
        use openecraft_dxf::dxf_import::title_block;
        if file.to_lowercase().ends_with(".svg") {
            let read = title_block_svg::title_block_items(&String::from_utf8_lossy(bytes));
            return self.take_drawn_title_block(ctx, file, read.map(|tb| (tb.items, tb.skipped)));
        }
        let text = if dwg::is_dwg(bytes) { dwg::to_dxf(bytes) } else { Ok(dwg::dxf_text(bytes).into_owned()) };
        let beside = |picture: &str| openecraft_ui::io::read_beside(file, picture, openecraft_core::symbol_image::MAX_BYTES);
        let read = text.and_then(|text| {
            if !title_block::exported(&text)? {
                return Err(tr("This drawing is no exported title block. Export one as DXF or DWG first, place your own in it with a CAD program and import that file.").into());
            }
            title_block::read_beside(&text, None, &Default::default(), None, 1.0, &beside)
        });
        self.take_drawn_title_block(ctx, file, read.map(|tb| (tb.items, tb.skipped)));
    }

    /// Adds the title block read from the drawing `file` (its elements and what was left out), or asks whether it replaces
    /// the one shown.
    fn take_drawn_title_block(&mut self, ctx: &egui::Context, file: &str, read: Result<(Vec<forms::FormItem>, Vec<String>), String>) {
        match read {
            Ok((items, skipped)) => {
                let short = crate::io::short_name(file);
                let name = short.rsplit_once('.').map_or(short.as_ref(), |(stem, _)| stem).trim().to_string();
                let drawn = DrawnTitleBlock { name, items, skipped };
                // The built-in ones cannot be replaced.
                if is_own_title_block(&self.session.prj, &self.forms_ui.form) {
                    self.forms_ui.import_ask = Some(drawn);
                } else {
                    self.add_drawn_title_block(ctx, drawn, false);
                }
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }

    /// Adds a title block read from a drawing, or gives its elements to the one shown, and shows it.
    fn add_drawn_title_block(&mut self, ctx: &egui::Context, drawn: DrawnTitleBlock, replace: bool) {
        let name = if replace { self.forms_ui.form.clone() } else { unused(&self.session.prj, drawn.name) };
        let done = super::edit_copy(&mut self.session, "title_block_from_dxf", |prj| {
            put_title_block(prj, &name, drawn.items);
            Ok::<_, String>(())
        });
        match done {
            Ok(_) => {
                self.notify_ok(ctx, tr_fmt!("Imported the title block {}", name));
                (self.forms_ui.form, self.forms_ui.item) = (name, None);
                if !drawn.skipped.is_empty() {
                    self.notify(ctx, tr_fmt!("Not imported: {}", drawn.skipped.join(", ")));
                }
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }

    /// Renames by the name typed into a name field, in the project it was typed for whichever is in front, and says
    /// why when the name is refused.
    pub(super) fn forms_rename_typed(&mut self, ctx: &egui::Context) {
        let Some(t) = self.forms_ui.typed_name.take() else { return };
        if self.session_of(t.project).is_none() {
            return;
        }
        let (front, shown) = (self.current, (self.forms_ui.form.clone(), self.forms_ui.scheme.clone()));
        self.activate(t.project);
        let renamed = forms_rename(&mut self.session, &mut self.forms_ui, t.old, &t.typed);
        self.activate(front);
        // The pane shows the project in front.
        if t.project != front {
            (self.forms_ui.form, self.forms_ui.scheme) = shown;
        }
        if let Err(e) = renamed {
            self.notify_error(ctx, e);
        }
    }

    /// Renames by the typed name once its field lost the focus (left, its tab or pane not shown, its window closed);
    /// called every frame after the panes are drawn. The field tells it had the focus where it is drawn (`typed_seen`):
    /// egui keeps the focus per viewport, so the main window does not see a field focused in a pane window.
    pub(super) fn forms_typed_left(&mut self, ctx: &egui::Context) {
        if !std::mem::take(&mut self.forms_ui.typed_seen) {
            self.forms_rename_typed(ctx);
        }
    }

    /// Keeps the text typed into a name field (`typed`, when it changed); a name typed before for another field or
    /// form is renamed first. `focused`: the field of the text has the focus.
    fn typed_into(&mut self, ctx: &egui::Context, typed: Option<TypedName>, focused: bool) {
        if let Some(t) = typed {
            if self.forms_ui.typed_name.as_ref().is_some_and(|b| (b.project, b.field, &b.old) != (t.project, t.field, &t.old)) {
                self.forms_rename_typed(ctx);
            }
            self.forms_ui.typed_name = Some(t);
        }
        self.forms_ui.typed_seen |= focused;
    }
}

#[cfg(test)]
mod tests;
