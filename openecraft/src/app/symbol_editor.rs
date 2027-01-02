use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::editor::Tool;
use crate::io;
pub(crate) use openecraft_panes::app::symbol_editor::*;
use openecraft_panes::app::replace_symbol::Outside;

impl App {
    /// Does what the Symbol editor pane asked.
    pub(super) fn symbols_asked(&mut self, ctx: &egui::Context, out: SymbolsOut) {
        self.tell(ctx, out.told);
        if let Some(purpose) = out.open {
            self.io.open(ctx, purpose);
        }
        if let Some((name, filter, content)) = out.export {
            self.export_bytes(ctx, name, filter, &content);
        }
        if let Some(key) = out.export_dxf {
            self.export_symbol_dxf(ctx, &key);
        }
        if let Some((key, name)) = out.place.and_then(|key| self.session.prj.symbol(&key).map(|def| (def.key, def.name))) {
            self.set_workspace(super::Workspace::Schematic);
            self.editor.set_tool(Tool::Place(key));
            self.notify(ctx, tr_fmt!("Click into the page to place {}", tr(name)));
        }
        if let Some((key, name)) = out.edit_builtin {
            let sections = self.sections();
            let (held, outside) = (self.pages_left_out(&sections), Outside::of(&self.session.prj, &key, &sections));
            self.symbol_step(ctx, Step::EditBuiltin { key, name, held, outside });
        }
        if let Some(key) = out.format {
            self.open_format(&key);
        }
        if let Some((key, number)) = out.number {
            let args = serde_json::json!({ "kind": "symbol", "key": key, "number": number });
            let refused = super::plugins_ui::run_named(&mut self.session, &self.plugins, "set_item_number", args).err();
            self.tell(ctx, refused.map(Err));
        }
    }

    /// Runs a step of the symbol library ([`symbol_step`]) and tells its message or why it was refused.
    pub(super) fn symbol_step(&mut self, ctx: &egui::Context, step: Step) {
        let told = symbol_step(&mut self.session, &mut self.symed, step);
        self.tell(ctx, told);
    }

    /// Exports the symbol `key` as a DXF drawing, its pictures as chosen in the pane.
    fn export_symbol_dxf(&mut self, ctx: &egui::Context, key: &str) {
        let Some(u) = self.session.prj.symbols.iter().find(|u| u.key == key).cloned() else { return };
        let name = format!("{}.dxf", drawing_stem(&u.name));
        let choice = self.shell.drawing_export;
        self.export_with_files(ctx, name, (tr("DXF drawing"), "dxf"), |stem, taken| symbol_dxf_files(&u, choice, stem, taken));
    }

    /// Imports the DXF or DWG drawing of the path `file`, told apart by its content, with the pictures beside it ([`Self::import_dxf_symbol`]).
    pub(super) fn import_drawing_symbol(&mut self, ctx: &egui::Context, file: &str, bytes: &[u8]) {
        match openecraft_dwg::dwg::drawing_dxf(bytes) {
            Ok(dxf) => {
                let name = io::short_name(file);
                let beside = |picture: &str| openecraft_ui::io::read_beside(file, picture, openecraft_core::symbol_image::MAX_BYTES);
                self.import_dxf_symbol(ctx, name.rsplit_once('.').map_or(name, |(stem, _)| stem), &dxf, beside);
            }
            Err(e) => self.notify_error(ctx, tr_fmt!("DWG import failed: {}", e)),
        }
    }

    /// The open symbol, when it has objects a drawing can be appended to.
    fn open_symbol_with_objects(&self) -> Option<String> {
        self.symed.sel.clone().filter(|key| self.session.prj.symbols.iter().any(|u| &u.key == key && (!u.prims.is_empty() || !u.pins.is_empty())))
    }

    /// Imports a DXF drawing as a user symbol of the project: asks for its size, unless it has connection points, and
    /// whether to append it when the open symbol has objects. A drawing that cannot be read changes nothing and says why.
    pub(super) fn import_dxf_symbol(&mut self, ctx: &egui::Context, name: &str, text: &str, beside: impl Fn(&str) -> Option<Vec<u8>>) {
        match openecraft_core::dxf_geometry::symbol_parts_beside(text, beside) {
            Ok(parts) => {
                if parts.skipped > 0 {
                    self.notify(ctx, tr_fmt!("Not imported: {} objects", parts.skipped));
                }
                let ask = DrawingAsk::new(name, self.open_symbol_with_objects(), parts, "import_dxf_symbol");
                if ask.open.is_some() || ask.parts.scalable() {
                    self.symed.open = true;
                    self.symed.drawing_ask = Some(ask);
                } else {
                    let told = add_drawing_symbol(&mut self.session, &mut self.symed, ask);
                    self.tell(ctx, told);
                }
            }
            Err(e) => self.notify_error(ctx, tr_fmt!("DXF import failed: {}", e)),
        }
    }

    /// Imports an SVG drawing: one of a symbol as the whole symbol, any other at the scale asked for.
    fn import_svg_symbol(&mut self, ctx: &egui::Context, name: &str, text: &str) {
        match openecraft_core::symbol_svg::symbol_parts(text) {
            Ok(parts) => {
                if parts.skipped > 0 {
                    self.notify(ctx, tr_fmt!("Not imported: {} objects", parts.skipped));
                }
                let whole = !parts.settings.is_empty();
                let ask = DrawingAsk::new(name, self.open_symbol_with_objects(), parts, "create_symbol_from_image");
                if ask.open.is_some() || !whole {
                    self.symed.open = true;
                    self.symed.drawing_ask = Some(ask);
                } else {
                    let told = add_drawing_symbol(&mut self.session, &mut self.symed, ask);
                    self.tell(ctx, told);
                }
            }
            Err(e) => self.notify_error(ctx, tr_fmt!("SVG import failed: {}", e)),
        }
    }

    /// Makes the bitmap `file` the fallback image of the part picture that was selected when the dialog was opened
    /// (`SymbolEditor::picture_target`); a picture gone meanwhile is refused and said.
    pub(super) fn symbol_picture_loaded(&mut self, ctx: &egui::Context, file: openecraft_core::document::Document) {
        let Some((key, prim)) = self.symed.picture_target.take() else {
            return self.notify_error(ctx, tr("The part picture is no longer in the symbol"));
        };
        self.symbol_step(ctx, Step::PartPicture { key, prim, file });
    }

    /// Asks for the size of the picture or SVG drawing `file` and where it goes; a new symbol is named after it and
    /// shown whole, its connection points are added in the symbol editor.
    pub(super) fn symbol_image_loaded(&mut self, ctx: &egui::Context, file: &str, bytes: &[u8]) {
        let name = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        if openecraft_core::symbol_svg::is_svg(bytes) {
            return self.import_svg_symbol(ctx, name, &String::from_utf8_lossy(bytes));
        }
        match openecraft_core::symbol_image::symbol(&self.session.prj.symbols, name, file, bytes, openecraft_core::symbol_image::WIDTH, None, Vec::new()) {
            Ok(u) => {
                self.symed.open = true;
                let parts = openecraft_core::dxf_geometry::SymbolParts::of(u.prims);
                self.symed.drawing_ask = Some(DrawingAsk { picture: true, ..DrawingAsk::new(name, self.open_symbol_with_objects(), parts, "create_symbol_from_image") });
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
