use openecraft_ui::icons::{self, Icon};
use openecraft_ui::ui_kit;
use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::editor::Tool;
use openecraft_core::geom::p;
use openecraft_core::letter_codes;
use crate::io::{self, Purpose};
use openecraft_core::symbols::Prim;
use openecraft_core::symlib::{self, SymbolLibrary, UserPin, UserSymbol};
use egui::RichText;
pub(crate) use openecraft_panes::app::symbol_editor::*;

/// Asks before a drawing is exported: how it holds its pictures (`inside`: in its own file; for symbols and title blocks
/// that have some) and with which guides it comes: the page `frame` of a title block and the `grid`; gives true for Export and false for Cancel.
pub(super) fn drawing_ask(ctx: &egui::Context, title: &str, inside: Option<&mut bool>, frame: Option<&mut bool>, grid: &mut bool) -> Option<bool> {
    let mut choice = None;
    egui::Modal::new(egui::Id::unique("drawing_pictures")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.label(RichText::new(title).strong());
        if let Some(inside) = inside {
            ui.radio_value(inside, false, tr("As files beside the drawing")).on_hover_text(tr("CAD programs show the pictures and can move them"));
            ui.radio_value(inside, true, tr("In one file with placeholders")).on_hover_text(tr("CAD programs show a box in place of a picture, OpenECraft reads the picture back"));
        }
        ui.add_space(4.0);
        ui.label(tr("Guides (not imported)"));
        if let Some(frame) = frame {
            ui.checkbox(frame, tr("Page frame and placeholders")).on_hover_text(tr("On a locked layer that is not plotted and not imported"));
        }
        ui.checkbox(grid, tr("Grid points")).on_hover_text(tr("On a locked layer that is not plotted and not imported"));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Export…")).clicked() {
                choice = Some(true);
            }
            if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                choice = Some(false);
            }
        });
    });
    choice
}

/// The DXF drawing of a symbol with the files of its pictures, none when the drawing holds them `inside`, and with the points of the `grid`.
fn symbol_dxf_files(u: &UserSymbol, inside: bool, grid: bool, stem: &str, taken: &dyn Fn(&str, &[u8]) -> bool) -> Result<io::FileSet, String> {
    let pictures = if inside { Vec::new() } else { openecraft_core::dxf::symbol_pictures(u, stem, taken) };
    let content = openecraft_dwg::dwg::symbol_dxf_2004(u, &pictures, grid)?.into_bytes();
    Ok(io::FileSet { content, beside: pictures.into_iter().map(|f| (f.name, f.bytes)).collect() })
}

impl App {
    #[allow(clippy::too_many_lines)]
    pub(super) fn symbol_editor_pane(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        if self.symed.drawing_ask.is_some() {
            self.drawing_import_ask(ctx);
        }
        if self.symed.export_ask.is_some() {
            self.symbol_export_ask(ctx);
        }
        let mut action = None;
        let (prj, se): (&openecraft_core::model::Project, _) = (&self.session.prj, &mut self.symed);
        se.shown(ui.ctx(), ui.ctx().cumulative_frame_nr());
        let mut written = None;
        let generation = self.session.prj.generation();
        if se.usage.as_ref().is_none_or(|(at, _)| *at != generation) {
            se.usage = Some((generation, std::sync::Arc::new(symlib::usage_counts(prj))));
        }
        let counts = se.usage.as_ref().map(|(_, c)| c.clone()).unwrap_or_default();
        // A built-in symbol stays selected while the pages use it.
        let builtin_sel = se.sel.as_deref().filter(|k| !prj.symbols.iter().any(|u| &u.key == k) && counts.get(*k).is_some_and(|n| *n > 0)).and_then(builtin_def);
        if builtin_sel.is_none() && se.sel.as_ref().map(|k| !prj.symbols.iter().any(|u| &u.key == k)).unwrap_or(true) {
            se.show_symbol(prj.symbols.first().map(|u| u.key.clone()));
        }
        ui.scope(|ui| {
            // The properties sit in a side panel the user resizes (egui remembers its width); the canvas takes the
            // room that is left, in width and height.
            let selected = se.sel.as_ref().and_then(|k| prj.symbols.iter().position(|u| &u.key == k));
            let mut edited = selected.map(|si| prj.symbols[si].clone());
            if let (Some(si), Some(u)) = (selected, edited.as_mut()) {
                se.keep_valid(u);
                let (min, default, _) = PROPS_WIDTH;
                let max = props_max(ui.available_width(), ui.spacing().item_spacing.x);
                let panel = egui::Panel::right("symbol_editor_props").resizable(true).default_size(default).size_range(min..=max).show(ui, |ui| {
                    let usage = counts.get(&prj.symbols[si].key).copied().unwrap_or(0);
                    egui::ScrollArea::vertical().id_salt("symprops").show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        for msg in symlib::problems(u) {
                            ui.colored_label(crate::style::lock(), format!("⚠ {msg}"));
                        }
                        if se.shows_elements() {
                            if let Some(a) = element_properties(ui, prj, se, u) {
                                action = Some(a);
                            }
                            return;
                        }
                        ui_kit::identity_header(ui, Icon::Symbol, &u.name, &tr_fmt!("Placed {}× in the project", usage), None, |_| ());
                        ui.weak(tr("Click an element in the drawing to edit it."));
                        ui_kit::card(ui, |ui| symbol_properties(ui, prj, u));
                        if let Some(a) = ui_kit::card(ui, |ui| input_properties(ui, se, u)) {
                            action = Some(a);
                        }
                        ui.horizontal_wrapped(|ui| {
                            if ui.add_enabled_ui(symlib::problems(u).is_empty(), |ui| icons::text_button(ui, Icon::Markup, tr("Place in schematic"))).inner.clicked() {
                                action = Some(Action::Place(u.key.clone()));
                            }
                            if ui.button(tr("Duplicate")).clicked() {
                                action = Some(Action::Duplicate(si, prj.symbols[si].key.clone()));
                            }
                            let del = ui.add_enabled_ui(usage == 0, |ui| icons::text_button(ui, Icon::Delete, tr("Delete"))).inner.on_disabled_hover_text(tr("The symbol is placed in the project"));
                            if del.clicked() {
                                action = Some(Action::Delete(si, prj.symbols[si].key.clone()));
                            }
                            if ship_menu(ui, &mut se.ship, &prj.symbols[si].key) {
                                action = Some(Action::SaveShipped(prj.symbols[si].key.clone()));
                            }
                        });
                    });
                });
                se.props = panel.response.rect;
            } else if let Some(def) = builtin_sel {
                let (min, default, _) = PROPS_WIDTH;
                let max = props_max(ui.available_width(), ui.spacing().item_spacing.x);
                let panel = egui::Panel::right("symbol_editor_props").resizable(true).default_size(default).size_range(min..=max).show(ui, |ui| {
                    if let Some(a) = builtin_properties(ui, prj, def, counts.get(def.key).copied().unwrap_or(0)) {
                        action = Some(a);
                    }
                });
                se.props = panel.response.rect;
            }
            ui.allocate_ui_with_layout(ui.available_size(), egui::Layout::left_to_right(egui::Align::Min), |ui| {
                // ------------------------------------------------ symbol list
                let list = ui.vertical(|ui| {
                    ui.set_width(ui.available_width().min(LIST_WIDTH));
                    ui.horizontal_wrapped(|ui| {
                        if icons::text_button(ui, Icon::Plus, tr("New")).clicked() {
                            let mut u = UserSymbol::default();
                            u.key = symlib::new_key(&prj.symbols, &u.name);
                            u.prims.push(Prim::Poly { pts: vec![p(-4.0, -4.0), p(4.0, -4.0), p(4.0, 4.0), p(-4.0, 4.0)], closed: true, fill: false, color: None, width: 0.0, dashed: false, paint: Default::default() });
                            u.pins = vec![UserPin { pos: p(0.0, -8.0), label: "1".into(), internal: false, ..Default::default() }, UserPin { pos: p(0.0, 8.0), label: "2".into(), internal: false, ..Default::default() }];
                            u.prims.push(Prim::Line { a: p(0.0, -8.0), b: p(0.0, -4.0), dashed: false, color: None, width: 0.0 });
                            u.prims.push(Prim::Line { a: p(0.0, 4.0), b: p(0.0, 8.0), dashed: false, color: None, width: 0.0 });
                            action = Some(Action::Add("new_user_symbol", Box::new(u)));
                        }
                        // Stays open while the search is used; the search has the focus when it opens.
                        let search_id = egui::Id::unique("symed_copy_search");
                        let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                        let (copy, _) = egui::containers::menu::MenuButton::new(tr("Copy built-in…")).config(config).ui(ui, |ui| {
                            ui.add(egui::TextEdit::singleline(&mut se.copy_query).id(search_id).hint_text(tr("Search (* and ? as placeholders)…")).desired_width(280.0).min_size(egui::vec2(280.0, 28.0)).align(egui::Align2::LEFT_CENTER));
                            let searching = !se.copy_query.trim().is_empty();
                            let nodes = se.copy_tree();
                            // As high as the tree up to 480 px: the popup's room would cut it to a few rows.
                            egui::ScrollArea::vertical().max_height(480.0).min_scrolled_height(360.0).show(ui, |ui| {
                                if nodes.is_empty() {
                                    ui.weak(tr("No symbol found"));
                                }
                                for node in nodes.iter() {
                                    if let Some(def) = copy_node(ui, node, &[], searching) {
                                        let mut u = symlib::from_def(def, &prj.symbols);
                                        if u.class.is_empty() {
                                            u.class = letter_codes::class_of_symbol(def).unwrap_or_default().to_string();
                                        }
                                        action = Some(Action::Add("copy_builtin_symbol", Box::new(u)));
                                        ui.close();
                                    }
                                }
                            });
                        });
                        if copy.clicked() {
                            ui.memory_mut(|m| m.request_focus(search_id));
                        }
                        if icons::text_button(ui, Icon::Image, tr("From drawing or image…")).on_hover_text(tr("Imports a drawing (DXF, DWG, SVG) or a picture (PNG, JPEG) in the size you choose, as a new symbol or into the open one; its connection points are added afterwards")).clicked() {
                            action = Some(Action::FromImage);
                        }
                    });
                    ui.horizontal(|ui| {
                        if icons::text_button(ui, Icon::Upload, tr("Import…")).on_hover_text(tr("Merge a symbol library file")).clicked() {
                            action = Some(Action::Import);
                        }
                        ui.add_enabled_ui(!prj.symbols.is_empty(), |ui| {
                            ui.menu_button(tr("Export…"), |ui| {
                                if ui.button(tr("All user symbols as library file")).clicked() {
                                    action = Some(Action::Export);
                                    ui.close();
                                }
                                let key = se.sel.clone().filter(|key| prj.symbols.iter().any(|u| &u.key == key));
                                if ui.add_enabled(key.is_some(), egui::Button::new(tr("The selected symbol as DXF drawing"))).clicked() {
                                    action = key.map(Action::ExportDxf);
                                    ui.close();
                                }
                            });
                        });
                    });
                    ui.separator();
                    openecraft_ui::ui_kit::segmented_tabs(ui, "symlist_filter", &UsageFilter::ALL.map(|(f, t)| (f, tr(t))), &mut se.filter);
                    // The search with its reset at the right.
                    let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                    ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled_ui(!se.list_query.is_empty(), |ui| icons::button(ui, Icon::Close, tr("Reset filter"))).inner.clicked() {
                            se.list_query.clear();
                        }
                        ui.add(egui::TextEdit::singleline(&mut se.list_query).hint_text(tr("Filter")).desired_width(f32::INFINITY));
                    });
                    egui::ScrollArea::vertical().id_salt("symlist").max_height(420.0).show(ui, |ui| {
                        let groups = list_groups(prj, &counts, se.filter, &se.list_query);
                        let mut pick = None;
                        for (group, rows) in &groups {
                            ui.label(RichText::new(group).strong());
                            for r in rows {
                                let text = if r.count > 0 { format!("{}  ({}×)", r.name, r.count) } else { r.name.clone() };
                                let text = if r.builtin { RichText::new(text).italics() } else { RichText::new(text) };
                                let row = ui.selectable_label(se.sel.as_ref() == Some(&r.key), text);
                                let row = if r.builtin {
                                    row.on_hover_text(tr("Built-in symbol: read only. Copy it into the project to change it."))
                                } else if let Some(d) = builtin_def(&r.based_on) {
                                    row.on_hover_text(tr_fmt!("Based on the built-in symbol {} ({})", tr(d.name), d.key))
                                } else {
                                    row
                                };
                                if row.clicked() {
                                    pick = Some(r.key.clone());
                                }
                            }
                        }
                        if let Some(k) = pick {
                            se.show_symbol(Some(k));
                            se.start = None;
                            se.points.clear();
                        }
                        if groups.is_empty() {
                            ui.weak(match se.filter {
                                UsageFilter::All => tr("No user symbols yet. Create one or copy a built-in symbol."),
                                UsageFilter::Used => tr("No symbol is placed in the project"),
                                UsageFilter::Unused => tr("Every symbol of the project is placed"),
                            });
                        }
                    });
                });
                se.list = list.response.rect;
                ui.separator();
                if let Some(u) = edited.as_mut() {
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            for group in SymTool::GROUPS {
                                for &(t, icon, label, tip) in group {
                                    if icons::toggle_button(ui, icon, tr(label), se.tool == t).on_hover_text(tr(tip)).clicked() {
                                        se.set_tool(t);
                                    }
                                }
                                ui.separator();
                            }
                            let snap = icons::toggle_button(ui, Icon::Grid, tr("Snap to grid"), se.snap).on_hover_text(tr("Graphics snap to 0.5 mm, connection points to the 4 mm grid; off: free placement"));
                            if snap.clicked() {
                                se.snap = !se.snap;
                            }
                        });
                        if se.tool == SymTool::Text {
                            ui.horizontal(|ui| {
                                ui.label(tr("Text"));
                                ui.text_edit_singleline(&mut se.text);
                            });
                        }
                        let reserve = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y;
                        canvas(ui, se, u, canvas_size(ui.available_size(), reserve));
                        // One line whatever the width, so that the room kept for it is the room it takes.
                        let hint = tr("Wheel: zoom · right click: cancel · graphics snap to 0.5 mm, connection points to the 4 mm grid");
                        ui.add(egui::Label::new(RichText::new(hint).weak()).truncate()).on_hover_text(hint);
                    });
                }
            });
            if let (Some(si), Some(edited)) = (selected, edited) {
                if !same_symbol(&edited, &prj.symbols[si]) {
                    written = Some((si, edited));
                }
            }
        });
        // Typing and dragging in the symbol: an edit that stays open until the gesture ends.
        if let Some((si, edited)) = written {
            if let Err(e) = open_symbol(&mut self.session, si, edited) {
                self.notify_error(ctx, e);
            }
        }
        match action {
            Some(Action::Import) => self.io.open(ctx, Purpose::Symbols),
            Some(Action::Export) => {
                let lib = SymbolLibrary { symbols: self.session.prj.symbols.to_vec() };
                let json = serde_json::to_string_pretty(&lib).unwrap_or_default();
                self.export(ctx, "symbols.json".into(), (tr("OpenECraft symbol library"), "json"), json);
            }
            Some(Action::ExportDxf(key)) => self.symed.export_ask = Some(key),
            Some(Action::Place(key)) => {
                if let Some((key, name)) = self.session.prj.symbol(&key).map(|def| (def.key, def.name)) {
                    self.set_workspace(super::Workspace::Schematic);
                    self.editor.set_tool(Tool::Place(key));
                    self.notify(ctx, tr_fmt!("Click into the page to place {}", tr(name)));
                }
            }
            Some(Action::SaveShipped(key)) => {
                let form = &self.symed.ship;
                let file = symlib::shipped_symbol(&self.session.prj, &key, Some(&form.key), form.standard, form.category, form.function_kind).and_then(|symbol| openecraft_core::storage::library::shipped_symbol_file(&symbol, form.standard));
                match file {
                    Ok((path, bytes)) => {
                        let name = path.rsplit('/').next().unwrap_or_default().to_string();
                        self.export_bytes(ctx, name, (tr("OpenECraft symbol file"), "json"), &bytes);
                    }
                    Err(e) => self.notify_error(ctx, e),
                }
            }
            Some(Action::Duplicate(index, key)) => self.symbol_step(ctx, Step::Copy { index, key }),
            Some(Action::Delete(index, key)) => self.symbol_step(ctx, Step::Remove { index, key }),
            Some(Action::Add(command, symbol)) => self.symbol_step(ctx, Step::Add { command, symbol }),
            Some(Action::EditBuiltin(key, name)) => {
                let held = self.pages_held_by_others();
                self.symbol_step(ctx, Step::EditBuiltin { key, name, held });
            }
            Some(Action::FallbackImage) => {
                // The picture is chosen later (on the web while the page goes on): the target is the one of now.
                self.symed.picture_target = self.session.prj.symbols.iter().find(|u| Some(&u.key) == self.symed.sel.as_ref()).and_then(|u| self.symed.selected(u).map(|i| (u.key.clone(), i)));
                self.io.open(ctx, Purpose::SymbolPicture);
            }
            Some(Action::FromImage) => self.io.open(ctx, Purpose::SymbolImage),
            Some(Action::EditFormat(key)) => self.open_format(&key),
            Some(Action::Inputs(change)) => {
                if let Some(key) = self.symed.sel.clone() {
                    self.symbol_step(ctx, Step::Inputs { key, change });
                }
            }
            None => {}
        }
    }

    /// Runs a step of the symbol library as one undo step and selects what it shows; a refused step changes nothing and
    /// says why.
    pub(super) fn symbol_step(&mut self, ctx: &egui::Context, step: Step) {
        let removing = matches!(step, Step::Remove { .. });
        match run_step(&mut self.session, step) {
            Ok((shown, told)) => {
                match shown {
                    Some(key) => self.symed.show_symbol(Some(key)),
                    None if removing => self.symed.show_symbol(None),
                    None => {}
                }
                if let Some(told) = told {
                    self.notify(ctx, told);
                }
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }

    /// Asks how the DXF drawing of a symbol holds its pictures and whether it has the grid; the choice is kept for the next export.
    fn symbol_export_ask(&mut self, ctx: &egui::Context) {
        let shown = self.symed.export_ask.as_ref().and_then(|key| self.session.prj.symbols.iter().find(|u| &u.key == key));
        let pictures = shown.is_some_and(|u| !openecraft_core::dxf::symbol_pictures(u, "symbol", |_, _| false).is_empty());
        let title = if pictures { tr("Pictures of the symbol") } else { tr("Symbol") };
        let shell = &mut self.shell;
        if let Some(export) = drawing_ask(ctx, title, pictures.then_some(&mut shell.symbol_pictures_inside), None, &mut shell.drawing_grid) {
            if let Some(key) = self.symed.export_ask.take().filter(|_| export) {
                self.export_symbol_dxf(ctx, &key);
            }
        }
    }

    /// Exports the symbol `key` as a DXF drawing, its pictures as chosen in [`Self::symbol_export_ask`].
    fn export_symbol_dxf(&mut self, ctx: &egui::Context, key: &str) {
        let Some(u) = self.session.prj.symbols.iter().find(|u| u.key == key).cloned() else { return };
        // A name such as "Motor 3/4" is no file name.
        let stem: String = u.name.trim().chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
        let name = format!("{}.dxf", if stem.is_empty() { "symbol" } else { stem.as_str() });
        let (inside, grid) = (self.shell.symbol_pictures_inside, self.shell.drawing_grid);
        self.export_with_files(ctx, name, (tr("DXF drawing"), "dxf"), |stem, taken| symbol_dxf_files(&u, inside, grid, stem, taken));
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
                    self.add_drawing_symbol(ctx, ask);
                }
            }
            Err(e) => self.notify_error(ctx, tr_fmt!("DXF import failed: {}", e)),
        }
    }

    /// Adds the drawing as a new symbol named after its file, unless its settings name another one.
    pub(super) fn add_drawing_symbol(&mut self, ctx: &egui::Context, ask: DrawingAsk) {
        let command = ask.command;
        let mut symbol = UserSymbol { name: ask.name.clone(), ..Default::default() };
        ask.scaled().apply_to(&mut symbol);
        symbol.name = symlib::unique_name(&self.session.prj.symbols, &symbol.library, &symbol.name);
        symbol.key = symlib::new_key(&self.session.prj.symbols, &symbol.name);
        // Beside the exported symbol: a copy has no place in the manual order and no item number of its own.
        if self.session.prj.symbols.iter().any(|u| u.library == symbol.library) {
            symbol.sort_key.clear();
        }
        if self.session.prj.symbols.iter().any(|u| u.number == symbol.number) {
            symbol.number.clear();
        }
        self.symed.open = true;
        let key = symbol.key.clone();
        self.symbol_step(ctx, Step::Add { command, symbol: Box::new(symbol) });
        self.symed.fit_pending |= self.symed.sel.as_ref() == Some(&key);
    }

    /// Asks for the size of a drawing or picture and whether it is imported as a new symbol or appended to the open
    /// symbol, when that has objects.
    fn drawing_import_ask(&mut self, ctx: &egui::Context) {
        let mut choice = None;
        let Some(ask) = &mut self.symed.drawing_ask else { return };
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("confirm_dxf_import")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(&ask.name).strong());
            if ask.parts.scalable() {
                ask.size_rows(ui);
                ui.add_space(8.0);
            }
            if ask.open.is_some() {
                ui.label(tr("The open symbol has objects: import the drawing as a new symbol or append it to the open symbol?"));
                ui.add_space(8.0);
            }
            ui.horizontal(|ui| {
                if ui.button(tr("Import as new symbol")).clicked() {
                    choice = Some(true);
                }
                if ask.open.is_some() && ui.button(tr("Append to the open symbol")).clicked() {
                    choice = Some(false);
                }
                if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                }
            });
        });
        if cancel {
            self.symed.drawing_ask = None;
        } else if let Some(new) = choice {
            self.import_asked_drawing(ctx, new);
        }
    }

    /// The answer to [`Self::drawing_import_ask`]: a `new` symbol, else appended to the open one.
    pub(super) fn import_asked_drawing(&mut self, ctx: &egui::Context, new: bool) {
        let Some(mut ask) = self.symed.drawing_ask.take() else { return };
        match ask.open.take().filter(|_| !new) {
            Some(key) => {
                self.symbol_step(ctx, Step::Append { key, parts: ask.scaled() });
                self.symed.fit_pending = true;
            }
            None => self.add_drawing_symbol(ctx, ask),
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
        match openecraft_core::symbol_image::symbol(&self.session.prj.symbols, name, file, bytes, openecraft_core::symbol_image::WIDTH, None, Vec::new()) {
            Ok(u) => {
                self.symed.open = true;
                self.symed.drawing_ask = Some(DrawingAsk::new(name, self.open_symbol_with_objects(), openecraft_core::dxf_geometry::SymbolParts::of(u.prims), "create_symbol_from_image"));
            }
            Err(e) => self.notify_error(ctx, e),
        }
    }
}

#[cfg(test)]
mod tests;
