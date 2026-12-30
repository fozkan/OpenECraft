//! The Insert center pane (see `crate::insert_center`): search, favorites, recently
//! used, and the tree of symbols, macros, devices and unplaced functions. A click starts
//! placing; a symbol, device or unplaced function dragged into the page is placed once
//! at the drop point and the tool stays.

use super::*;
use super::edit_copy;
use crate::editor::{symbol_icon, PlacePayload};
use crate::insert_center::{CatalogCache, CatalogNode, Entry, InsertCenter};
use openecraft_core::item_number::ItemNumber;
use openecraft_core::macro_class::MacroClassExt;
use openecraft_core::macros::{self, Macro, MacroKind, MacroLibrary};
use openecraft_core::parts::PartsDb;
use openecraft_core::properties::PropDef;
use openecraft_core::symlib::ema;
use std::collections::BTreeMap;

impl Entry {
    /// The key of a symbol entry, as the editor places it.
    pub fn symbol_key(&self, prj: &Project) -> Option<&'static str> {
        match self {
            Entry::Symbol(k) => prj.next_picker_symbol(k),
            _ => None,
        }
    }
}

/// What a row of the Insert center asks for.
pub enum Pick {
    Insert(Entry),
    Favorite(Entry),
    /// A favorite and the one to put it before (`None`: the end).
    MoveFavorite(String, Option<String>),
    /// A symbol of the project library and the one of its library to put it before (`None`: the end).
    MoveSymbol(String, Option<String>),
    Variant(String, String),
    Unplaced(openecraft_core::unplaced::Unplaced),
}

/// A click of the Insert center that changes the project: one undo step each ([`insert_center_step`]).
pub enum Step {
    /// A macro entry: the property definitions it brings along are taken over as the project setting says; a page macro
    /// is inserted after page `after` (the values fill its placeholders).
    Macro(usize, Macro, BTreeMap<String, String>),
    /// A page macro as a new page after page `after`, when the question about its definitions is answered: with `true` they
    /// are taken over in the same step.
    InsertPage(usize, Macro, BTreeMap<String, String>, bool),
    /// The property definitions of a window macro, after the question about them was answered with yes.
    TakeProperties(Macro),
    /// The symbols of the representations of a part, put in the project for the previews or the window macro.
    Install(Vec<ema::Variant>),
    /// The symbol and pin labels the part places (the representation `key`; none: its main function); the definition
    /// of the symbol comes into the project.
    PartSymbol(Box<parts::Part>, Option<String>),
}

/// What a [`Step`] gives back.
pub enum Done {
    /// The page macro is the page with the index.
    Page(usize),
    /// A window macro is ready to be placed.
    Window,
    /// The macro brings these property definitions and the project asks first; nothing changed.
    Missing(Vec<PropDef>),
    /// The symbol and the pin labels of a part (`None`: it has no function with a symbol).
    Symbol(Option<(&'static str, Vec<String>)>),
    /// Done, nothing to hand over.
    Nothing,
}

/// Runs the click `step` as one undo step (an edit still open is committed first). The macros and the symbols of a part have
/// no command that does exactly this (the command of the drawing plugin takes a macro library file and always takes the
/// definitions over), so they are steps of the pane; nothing changes when there is nothing to put in, or when it fails.
pub fn insert_center_step(session: &mut Session, step: Step) -> Result<Done, String> {
    match step {
        Step::Macro(after, m, values) => {
            let mut done = Done::Window;
            edit_copy(session, "insert_macro", |prj| {
                let missing = macros::import_properties(prj, &m, true);
                done = if !missing.is_empty() {
                    Done::Missing(missing)
                } else if m.kind == MacroKind::Page {
                    Done::Page(macros::insert_page(prj, after, &m, &values)?)
                } else {
                    m.placed(prj, &values)?;
                    Done::Window
                };
                Ok(())
            })?;
            Ok(done)
        }
        Step::TakeProperties(m) => edit_copy(session, "insert_macro", |prj| {
            macros::accept_properties(prj, &m);
            Ok(())
        })
        .map(|()| Done::Window),
        Step::InsertPage(after, m, values, accept) => {
            let mut at = 0;
            edit_copy(session, "insert_macro", |prj| {
                if m.kind != MacroKind::Page {
                    return Err(tr_fmt!("The macro {} does not hold a whole page", m.name));
                }
                if accept {
                    macros::accept_properties(prj, &m);
                }
                at = macros::insert_page(prj, after, &m, &values)?;
                Ok(())
            })?;
            Ok(Done::Page(at))
        }
        Step::Install(variants) => edit_copy(session, "install_part_symbols", |prj| {
            ema::install(&mut prj.symbols, &variants);
            Ok(())
        })
        .map(|()| Done::Nothing),
        Step::PartSymbol(part, key) => {
            let mut choice = None;
            edit_copy(session, "install_part_symbols", |prj| {
                choice = ema::part_symbol(prj, &part, key.as_deref());
                Ok(())
            })?;
            Ok(Done::Symbol(choice))
        }
    }
}

/// The device list stops after this many parts (the search narrows it).
pub const DEVICES_SHOWN: usize = 200;

/// Reserve the entire list, but create widgets only where the parent scroll area clips it.
pub fn visible_rows(ui: &mut egui::Ui, height: f32, count: usize, mut row: impl FnMut(&mut egui::Ui, usize)) {
    let stride = height + ui.spacing().item_spacing.y;
    let size = egui::vec2(ui.available_width(), (stride * count as f32 - ui.spacing().item_spacing.y).max(0.0));
    let rect = egui::Rect::from_min_size(ui.cursor().min, size);
    let clip = ui.clip_rect();
    if rect.intersects(clip) {
        let start = ((clip.top() - rect.top()) / stride).floor().max(0.0) as usize;
        let end = (((clip.bottom() - rect.top()) / stride).ceil().max(0.0) as usize).min(count);
        ui.skip_ahead_auto_ids(start);
        for index in start..end {
            let top = rect.top() + index as f32 * stride;
            let row_rect = egui::Rect::from_min_size(egui::pos2(rect.left(), top), egui::vec2(size.x, height));
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt(index).max_rect(row_rect));
            child.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            row(&mut child, index);
        }
        ui.skip_ahead_auto_ids(count - end);
    } else {
        ui.skip_ahead_auto_ids(count);
    }
    ui.allocate_space(size);
}

/// Which entries of a list move up and down in their context menu.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Moves {
    None,
    Favorites,
    /// The symbols of a project library, in the order of the project.
    Symbols,
}

/// The lists the Insert center shows and keeps between frames.
pub struct InsertState<'a> {
    pub center: &'a mut InsertCenter,
    pub catalog: &'a mut CatalogCache,
    /// The rows of the Unplaced pane, listed here too.
    pub unplaced: &'a mut super::unplaced_pane::UnplacedPane,
}

/// What the Insert center asks of the window.
#[derive(Default)]
pub struct InsertOut {
    /// The favorites to save in a file.
    pub export: Option<String>,
    /// A file with favorites to open.
    pub import: bool,
    /// What was clicked, but the favorites, which the pane keeps.
    pub pick: Option<Pick>,
}

/// What the rows and tiles of the Insert center read.
struct Entries<'a> {
    prj: &'a Project,
    macro_lib: &'a MacroLibrary,
    parts_db: &'a PartsDb,
    center: &'a InsertCenter,
    /// The symbol being placed.
    placing: Option<&'a str>,
}

impl Entries<'_> {
    /// Whether a favorite or a recently used entry is still offered: not a retired symbol.
    fn offered(&self, e: &Entry) -> bool {
        !matches!(e, Entry::Symbol(k) if openecraft_core::symlib::project_symbol(self.prj, k).is_some_and(|u| u.retired))
    }

    /// The values of a preset of a macro.
    fn preset(&self, name: &str, preset: &str) -> Option<&BTreeMap<String, String>> {
        macros::find(self.prj, self.macro_lib, name)?.value_sets.iter().find(|v| v.name == preset).map(|v| &v.values)
    }

    /// Title, further texts to search and icon of an entry.
    fn entry_texts(&self, e: &Entry) -> Option<(String, String, Icon)> {
        match e {
            Entry::Symbol(k) => self.prj.symbol(k).map(|d| {
                let title = if d.plc_channel.is_some() { d.name.rsplit_once(" (").map_or(d.name,|(name,_)|name) } else { d.name };
                (tr(title).to_string(), format!("{} {} {}", d.name, d.letter, d.category.title()), Icon::Symbol)
            }),
            Entry::Macro(n) => macros::find(self.prj, self.macro_lib, n).map(|m| (m.name.clone(), format!("{} {}", m.category, m.description), Icon::Macro)),
            Entry::Preset(m, p) => self.preset(m, p).map(|_| (format!("{m}: {p}"), String::new(), Icon::Macro)),
            Entry::Part(n) => parts::lookup(self.prj, Some(self.parts_db), n).map(|p| (p.number.clone(), format!("{} {} {}", p.description, p.manufacturer, p.group), Icon::Parts)),
        }
    }

    /// A node of the symbol or macro tree (its id is its prefix): the nodes below it, then its
    /// entries with their item numbers; `path` holds the titles of the nodes above it.
    fn catalog_node<'a>(&self, ui: &mut egui::Ui, node: &'a CatalogNode, path: &[&'a str], searching: bool, pick: &mut Option<Pick>) {
        let mut path = path.to_vec();
        path.push(&node.title);
        egui::CollapsingHeader::new(format!("{} ({})", node.title, node.count))
            .id_salt(("ic_node", &node.prefix))
            .default_open(node.initially_open)
            .open(searching.then_some(true))
            .show(ui, |ui| {
                for child in &node.children {
                    self.catalog_node(ui, child, &path, searching, pick);
                }
                self.numbered_rows(ui, &node.items, &path, pick);
            });
    }

    /// Entries of the tree with their item numbers, dim at the right; the tooltip of a number
    /// is the path of nodes it lies in. Only the rows shown format their numbers.
    fn numbered_rows(&self, ui: &mut egui::Ui, items: &[(Option<ItemNumber>, Entry)], path: &[&str], pick: &mut Option<Pick>) {
        if self.center.tiles {
            self.entry_tiles(ui, items.len(), |i| &items[i].1, Moves::Symbols, pick);
            return;
        }
        self.rows(ui, items.len(), |i| (&items[i].1, items[i].0.as_ref()), path, pick);
    }

    /// Entries as rows with a small preview; right click or the star adds a favorite.
    fn entry_rows(&self, ui: &mut egui::Ui, list: &[Entry], pick: &mut Option<Pick>) {
        if self.center.tiles {
            self.entry_tiles(ui, list.len(), |i| &list[i], Moves::None, pick);
            return;
        }
        self.rows(ui, list.len(), |i| (&list[i], None), &[], pick);
    }

    /// The rows of [`Self::entry_rows`]: `entry` gives the entry of a row and its item number,
    /// shown with the path of nodes it lies in as its tooltip.
    fn rows<'a>(&self, ui: &mut egui::Ui, len: usize, entry: impl Fn(usize) -> (&'a Entry, Option<&'a ItemNumber>), path: &[&str], pick: &mut Option<Pick>) {
        let active = self.placing.map(|k| Entry::Symbol(k.to_string()));
        visible_rows(ui, 26.0_f32.max(ui.spacing().interact_size.y), len, |ui, index| {
            let (e, number) = entry(index);
            let Some((title, _, icon)) = self.entry_texts(e) else { return };
            ui.horizontal(|ui| {
                if matches!(e, Entry::Preset(..)) {
                    ui.add_space(22.0);
                }
                let preview = match e {
                    Entry::Symbol(k) => symbol_icon(ui, self.prj, k, egui::vec2(36.0, 26.0)),
                    _ => icons::show(ui, icon, 22.0).interact(egui::Sense::click()),
                };
                // Symbols: the identifying letter as a badge; parts and macros: the
                // description. The whole text shows on hover (the pane may clip it).
                let (letter, about) = match e {
                    Entry::Symbol(k) => (self.prj.symbol(k).map(|d| d.letter.to_string()).unwrap_or_default(), String::new()),
                    Entry::Part(n) => (String::new(), parts::lookup(self.prj, Some(self.parts_db), n).map(|p| p.description.clone()).unwrap_or_default()),
                    Entry::Macro(n) => (String::new(), macros::find(self.prj, self.macro_lib, n).map(|m| m.description.clone()).unwrap_or_default()),
                    Entry::Preset(m, p) => {
                        let values = self.preset(m, p).into_iter().flatten().filter(|(_, v)| !v.trim().is_empty());
                        (String::new(), values.map(|(name, v)| format!("{name}={v}")).collect::<Vec<_>>().join(", "))
                    }
                };
                let mut full = if about.is_empty() { title.clone() } else { format!("{title} – {about}") };
                // The abbreviations and synonyms the search finds the entry by.
                let keywords = openecraft_core::keywords::keywords(&full);
                if !keywords.is_empty() {
                    full = format!("{full}
{}", tr_fmt!("Keywords: {}", keywords));
                }
                // Below its macro a preset needs no name of it.
                let text = if let Entry::Preset(_, preset) = e { preset.clone() } else { title.clone() };
                let selected = active.as_ref() == Some(e);
                // Star and letter stay at the right edge; a long title is shortened
                // (the whole text shows on hover).
                let fav = self.center.is_favorite(e);
                let (lbl, star) = ui
                    .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let star = icons::toggle_button(ui, if fav { Icon::StarFilled } else { Icon::Star }, tr("Favorite"), fav);
                        if !letter.is_empty() {
                            ui.label(RichText::new(&letter).small().monospace().weak()).on_hover_text(tr_fmt!("Identifying letter: {}", letter));
                        }
                        if let Some(number) = number {
                            let number = number.to_string();
                            let tip = path.iter().copied().chain([number.as_str()]).collect::<Vec<_>>().join(" › ");
                            ui.label(RichText::new(number.as_str()).small().weak()).on_hover_text(tip);
                        }
                        let lbl = ui
                            .with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                let label = |ui: &mut egui::Ui| ui.add(egui::Button::selectable(selected, text.as_str()).truncate());
                                // Symbols can be dragged into the page as well.
                                let lbl = if let Entry::Part(number) = e {
                                    openecraft_ui::part_editor::drag_row(ui, true, number, label)
                                } else if let Some(symbol) = e.symbol_key(self.prj) {
                                    let payload = PlacePayload { symbol, tag: String::new(), label: String::new(), pins: Vec::new() };
                                    drag_source(ui, ui.make_persistent_id(("ic_drag", symbol)), payload, label)
                                } else {
                                    label(ui)
                                };
                                if letter.is_empty() && !about.is_empty() {
                                    ui.add(egui::Label::new(RichText::new(&about).small().weak()).truncate());
                                }
                                lbl
                            })
                            .inner;
                        (lbl.on_hover_text(&full), star)
                    })
                    .inner;
                if preview.clicked() || lbl.clicked() {
                    *pick = Some(Pick::Insert(e.clone()));
                }
                if star.clicked() {
                    *pick = Some(Pick::Favorite(e.clone()));
                }
                lbl.context_menu(|ui| {
                    if ui.button(if fav { tr("Remove from favorites") } else { tr("Add to favorites") }).clicked() {
                        *pick = Some(Pick::Favorite(e.clone()));
                        ui.close();
                    }
                    self.symbol_move_buttons(ui, e, len, |i| entry(i).0, pick);
                });
            });
        });
    }

    /// Move up and Move down in the context menu of `e`, a symbol of the project library: among the
    /// `len` entries shown with it, all of its library.
    fn symbol_move_buttons<'a>(&self, ui: &mut egui::Ui, e: &Entry, len: usize, entry: impl Fn(usize) -> &'a Entry, pick: &mut Option<Pick>) {
        let Entry::Symbol(key) = e else { return };
        if !key.starts_with(openecraft_core::symlib::PREFIX) {
            return;
        }
        let shown: Vec<&str> = (0..len)
            .filter_map(|i| match entry(i) {
                Entry::Symbol(k) => Some(k.as_str()),
                _ => None,
            })
            .collect();
        let Some(at) = shown.iter().position(|k| *k == key.as_str()) else { return };
        for (up, title) in [(true, tr("Move up")), (false, tr("Move down"))] {
            let there = if up { at > 0 } else { at + 1 < shown.len() };
            if ui.add_enabled(there, egui::Button::new(title)).clicked() {
                *pick = self.prj.symbols.move_step(key, &shown, up).map(|(key, before)| Pick::MoveSymbol(key, before));
                ui.close();
            }
        }
    }

    /// Entries as tiles (favorites, recently used, tile view); the favorites and the symbols of a
    /// project library move up and down in their context menu.
    fn entry_tiles<'a>(&self, ui: &mut egui::Ui, len: usize, entry: impl Fn(usize) -> &'a Entry, moves: Moves, pick: &mut Option<Pick>) {
        // Only the keys of the favorites are needed in every frame.
        let keys: Vec<String> = if moves == Moves::Favorites { (0..len).map(|i| entry(i).key()).collect() } else { Vec::new() };
        let columns = ((ui.available_width() + ui.spacing().item_spacing.x) / (64.0 + ui.spacing().item_spacing.x)).floor().max(1.0) as usize;
        let height = 40.0 + ui.spacing().item_spacing.y + 2.0 * egui::TextStyle::Small.resolve(ui.style()).size * 1.5;
        visible_rows(ui, height, len.div_ceil(columns), |ui, row| {
            ui.horizontal(|ui| {
            for index in (row * columns..len).take(columns) {
                let e = entry(index);
                let Some((title, _, icon)) = self.entry_texts(e) else { continue };
                ui.vertical(|ui| {
                    ui.set_width(64.0);
                    let r = match e {
                        Entry::Symbol(k) => match e.symbol_key(self.prj) {
                            Some(symbol) => {
                                let payload = PlacePayload { symbol, tag: String::new(), label: String::new(), pins: Vec::new() };
                                drag_source(ui, ui.make_persistent_id(("ic_drag", symbol)), payload, |ui| symbol_icon(ui, self.prj, k, egui::vec2(56.0, 40.0)))
                            }
                            None => symbol_icon(ui, self.prj, k, egui::vec2(56.0, 40.0)),
                        },
                        Entry::Part(n) => openecraft_ui::part_editor::drag_row(ui, true, n, |ui| icons::show(ui, icon, 40.0).interact(egui::Sense::click())),
                        _ => icons::show(ui, icon, 40.0).interact(egui::Sense::click()),
                    };
                    // Bound the caption to two lines so scrolling can skip entire tile rows.
                    let mut caption = egui::text::LayoutJob::simple(title.clone(), egui::TextStyle::Small.resolve(ui.style()), ui.visuals().text_color(), 64.0);
                    caption.wrap.max_rows = 2;
                    ui.add(egui::Label::new(caption).wrap()).on_hover_text(&title);
                    let r = r.on_hover_text(&title);
                    if r.clicked() {
                        *pick = Some(Pick::Insert(e.clone()));
                    }
                    let fav = self.center.is_favorite(e);
                    r.context_menu(|ui| {
                        if ui.button(if fav { tr("Remove from favorites") } else { tr("Add to favorites") }).clicked() {
                            *pick = Some(Pick::Favorite(e.clone()));
                            ui.close();
                        }
                        if moves == Moves::Symbols {
                            self.symbol_move_buttons(ui, e, len, &entry, pick);
                        }
                        if moves == Moves::Favorites {
                            for (up, title) in [(true, tr("Move up")), (false, tr("Move down"))] {
                                let step = openecraft_core::model::list_step(&keys, index, up);
                                if ui.add_enabled(step.is_some(), egui::Button::new(title)).clicked() {
                                    *pick = step.map(|(key, before)| Pick::MoveFavorite(key, before));
                                    ui.close();
                                }
                            }
                        }
                    });
                });
            }
            });
        });
    }
}

/// The Insert center; `placing` is the symbol being placed, shown as chosen.
#[allow(clippy::too_many_lines)]
pub fn insert_center_pane(session: &Session, macro_lib: &MacroLibrary, parts_db: &PartsDb, st: &mut InsertState<'_>, placing: Option<&str>, ui: &mut egui::Ui) -> InsertOut {
    let mut out = InsertOut::default();
    let mut pick: Option<Pick> = None;
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        openecraft_ui::ui_kit::row_from_right(ui, |ui| {
            let r = icons::button(ui, Icon::Dots, tr("Favorites"));
            egui::Popup::menu(&r).show(|ui| {
                if ui.button(tr("Export favorites…")).clicked() {
                    out.export = Some(st.center.favorites_json());
                    ui.close();
                }
                if ui.button(tr("Import favorites…")).clicked() {
                    out.import = true;
                    ui.close();
                }
            });
            let (icon, tip) = if st.center.tiles { (Icon::List, tr("Show as list")) } else { (Icon::Grid, tr("Show as tiles")) };
            if icons::button(ui, icon, tip).clicked() {
                st.center.tiles = !st.center.tiles;
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                icons::show(ui, Icon::Find, 16.0);
                let w = ui.available_width().max(60.0);
                ui.add(egui::TextEdit::singleline(&mut st.center.query).hint_text(tr("Search (* and ? as placeholders)…")).desired_width(w));
            });
        });
    });
    let entries = Entries { prj: &session.prj, macro_lib, parts_db, center: st.center, placing };
    let searching = !entries.center.query.trim().is_empty();
    egui::ScrollArea::vertical().id_salt("insert_center").auto_shrink([false, false]).show(ui, |ui| {
        if !searching {
            for (title, list, moves) in [(tr("Favorites"), entries.center.shown_favorites(|e| entries.offered(e) && entries.entry_texts(e).is_some()), Moves::Favorites), (tr("Recently used"), entries.center.recent().into_iter().filter(|e| entries.offered(e)).collect(), Moves::None)] {
                if list.is_empty() {
                    continue;
                }
                openecraft_ui::ui_kit::card(ui, |ui| {
                    openecraft_ui::ui_kit::card_header(ui, title);
                    entries.entry_tiles(ui, list.len(), |i| &list[i], moves, &mut pick);
                });
                ui.add_space(6.0);
            }
        }
        // Symbols: the user's libraries, then the built-in symbols by their item numbers.
        let groups = st.catalog.get(&session.prj, parts_db, entries.center);
        egui::CollapsingHeader::new(RichText::new(tr("Symbols")).strong()).id_salt("ic_symbols").default_open(true).open(searching.then_some(true)).show(ui, |ui| {
            for node in groups.iter() {
                entries.catalog_node(ui, node, &[], searching, &mut pick);
            }
        });
        // Macros of the project and of the macro library by their category paths.
        let macros = st.catalog.macros(&macros::available(&session.prj, macro_lib), entries.center);
        let count = macros.count;
        egui::CollapsingHeader::new(RichText::new(tr_fmt!("Macros ({})", count)).strong()).id_salt("ic_macros").open(searching.then_some(count > 0)).show(ui, |ui| {
            for node in &macros.children {
                entries.catalog_node(ui, node, &[], searching, &mut pick);
            }
            entries.numbered_rows(ui, &macros.items, &[], &mut pick);
            if count == 0 {
                ui.weak(tr("(no entries)"));
            }
        });
        // Devices: parts with function templates (the first function is placed).
        let mut devices: Vec<Entry> = Vec::new();
        let mut found = 0;
        for p in session.prj.parts.iter().chain(parts_db.summaries().iter()) {
            if p.functions.is_empty() && !p.has_eplan_representations() {
                continue;
            }
            let maker = parts_db.manufacturers.shown(&p.manufacturer);
            if searching && !entries.center.matches(&[&p.number, &p.description, &p.manufacturer, &p.group, maker, parts_db.manufacturers.other(maker).unwrap_or_default()]) {
                continue;
            }
            let e = Entry::Part(p.number.clone());
            if !devices.contains(&e) {
                found += 1;
                if devices.len() < DEVICES_SHOWN {
                    devices.push(e);
                }
            }
        }
        egui::CollapsingHeader::new(RichText::new(tr_fmt!("Devices ({})", found)).strong())
            .id_salt("ic_devices").default_open(true)
            .open(searching.then_some(!devices.is_empty()))
            .show(ui, |ui| {
                ui.weak(tr("Parts with functions: the device gets the part, its first function is placed."));
                entries.entry_rows(ui, &devices, &mut pick);
                if let Some(part) = entries.center.variant_part.as_ref().and_then(|n| parts::lookup(&session.prj, Some(parts_db), n)) {
                    ui.separator();
                    let plc = part.eplan_variants.iter().any(|v| !v["symbol"]["plc_channel"].is_null());
                    egui::CollapsingHeader::new(tr("Representations")).id_salt(("variants",&part.number)).default_open(!plc).show(ui,|ui| {
                    for v in &part.eplan_variants {
                        let Some(key) = v["symbol"]["key"].as_str() else {
                            ui.weak(v["error"].as_str().map_or_else(|| v.to_string(), str::to_owned));
                            continue;
                        };
                        ui.horizontal(|ui| {
                            let preview = symbol_icon(ui, &session.prj, key, egui::vec2(64.,48.));
                            let title = v["symbol"]["name"].as_str().unwrap_or(key);
                            let caption = v["symbol"]["plc_channel"]["designation"].as_str().map(|channel| format!("{title} · {channel}"));
                            let button = ui.button(caption.as_deref().unwrap_or(title)).on_hover_text(v["description"].as_str().unwrap_or(""));
                            if preview.clicked() || button.clicked() {
                                pick = Some(Pick::Variant(part.number.clone(), key.to_owned()));
                            }
                        });
                        if let Some(warnings) = v["warnings"].as_array().filter(|list| !list.is_empty()) {
                            ui.weak(warnings.iter().filter_map(|w| w.as_str()).collect::<Vec<_>>().join(", "));
                        }
                        if let Some(missing)=v["unresolved"].as_array().filter(|refs|!refs.is_empty()){
                            egui::CollapsingHeader::new(tr_fmt!("Unresolved placements ({})",missing.len())).id_salt((&part.number,key,"unresolved")).show(ui,|ui|{
                                for r in missing {
                                    let master=r["master"].as_str().unwrap_or("");
                                    let designations=r["designations"].as_array().into_iter().flatten().filter_map(|p|p.as_str()).collect::<Vec<_>>().join("; ");
                                    ui.horizontal(|ui|{
                                        if let Some((lib_id,_))=master.rsplit_once('/') {
                                            let review=format!("user:pdf-review:{}",lib_id.replace('/',":"));
                                            if session.prj.symbol(&review).is_some(){
                                                symbol_icon(ui,&session.prj,&review,egui::vec2(48.,32.)).on_hover_text(tr("Reference artwork without pin anchors"));
                                            }
                                        }
                                        ui.label(format!("{}  {}  {}  {}",master,r["object"].as_str().unwrap_or(""),r["plug"].as_str().unwrap_or(""),designations)).on_hover_text(r["reason"].as_str().unwrap_or(""));
                                    });
                                }
                            });
                        }
                    }
                    });
                }
                if found > devices.len() {
                    ui.colored_label(crate::style::warning(), tr_fmt!("{} of {} devices shown – refine the search", devices.len(), found));
                }
            });
        // Unplaced functions of the project.
        st.unplaced.show(ui.ctx(), session, parts_db);
        let unplaced: Vec<_> = st.unplaced.entries()
            .filter(|u| !searching || entries.center.matches(&[&u.tag, &u.title, &u.label])).collect();
        egui::CollapsingHeader::new(RichText::new(tr_fmt!("Unplaced ({})", unplaced.len())).strong())
            .id_salt("ic_unplaced")
            .open(searching.then_some(!unplaced.is_empty()))
            .show(ui, |ui| {
                ui.weak(tr("Drag an entry into the page, or click it and then click into the page."));
                visible_rows(ui, ui.spacing().interact_size.y, unplaced.len(), |ui, index| {
                    let u = unplaced[index];
                    let payload = PlacePayload { symbol: u.symbol, tag: u.tag.clone(), label: u.label.clone(), pins: u.pins.clone() };
                    let r = drag_source(ui, ui.make_persistent_id(("ic_unplaced", &u.tag, &u.title)), payload, |ui| ui.link(format!("{}  {}", u.tag, u.title)));
                    if r.clicked() {
                        pick = Some(Pick::Unplaced(u.clone()));
                    }
                });
            });
    });
    // The favorites are the pane's own.
    match pick {
        Some(Pick::Favorite(e)) => st.center.toggle_favorite(&e),
        Some(Pick::MoveFavorite(key, before)) => {
            st.center.move_favorite(&key, before.as_deref());
        }
        pick => out.pick = pick,
    }
    out
}

#[cfg(test)]
mod tests;
