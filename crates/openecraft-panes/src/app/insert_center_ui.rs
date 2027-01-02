//! The Insert center pane (see `crate::insert_center`): search, favorites, recently
//! used, and the tree of symbols, macros, devices and unplaced functions. A click starts
//! placing; a symbol, device or unplaced function dragged into the page is placed once
//! at the drop point and the tool stays.

use super::*;
use super::edit_copy;
use crate::editor::{symbol_icon, PlacePayload};
use crate::insert_center::{CatalogCache, CatalogNode, Entry, InsertCenter, RECENT, SECTIONS};
use openecraft_canvas::{dropped, panel_ui::drop_line};
use openecraft_core::item_number::ItemNumber;
use openecraft_core::macro_class::MacroClassExt;
use openecraft_core::macros::{self, Macro, MacroLibrary};
use openecraft_core::parts::PartsDb;
use openecraft_core::properties::PropDef;
use openecraft_core::symlib::ema;
use std::collections::BTreeMap;

mod representations;

impl Entry {
    /// The key of a symbol entry, as the editor places it.
    pub fn symbol_key(&self, prj: &Project) -> Option<&'static str> {
        match self {
            Entry::Symbol(k) => prj.next_picker_symbol(k),
            _ => None,
        }
    }
}

/// A part to be placed whose imported symbol lacks poles (`unplaced::lacks_poles`): the user says with which symbol.
#[derive(Clone, Debug, PartialEq)]
pub struct PolesQuestion {
    pub number: String,
    /// The connection points the imported symbol lacks.
    pub missing: Vec<String>,
    /// Where the part was dropped; `None`: it is placed by the next click.
    pub drop: Option<PolesDrop>,
}

/// The page (its id) and the place a part was dropped at, and whether it came into the parts database for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PolesDrop {
    pub page: u64,
    pub at: openecraft_core::geom::P,
    pub imported: bool,
}

/// The answer to a [`PolesQuestion`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PolesAnswer {
    BuiltIn,
    Imported,
    Cancel,
}

/// Asks with which symbol the part is placed; the answer.
pub fn ask_poles(ctx: &egui::Context, q: &PolesQuestion) -> Option<PolesAnswer> {
    let mut answer = None;
    egui::Modal::new(egui::Id::unique("part_without_poles")).show(ctx, |ui| {
        ui.set_width(460.0);
        ui.label(tr_fmt!("The imported symbol of {} lacks connection points of its poles: {}", q.number, q.missing.join(" ")));
        ui.add_space(4.0);
        ui.label(tr("The built-in symbol has all poles; the other connections of the part are placed as symbols of their own. The imported symbol is the drawing of the manufacturer without these poles."));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Place the built-in symbol")).clicked() {
                answer = Some(PolesAnswer::BuiltIn);
            }
            if ui.button(tr("Place the imported symbol")).clicked() {
                answer = Some(PolesAnswer::Imported);
            }
            if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(PolesAnswer::Cancel);
            }
        });
    });
    answer
}

/// Where an entry of the symbol tree goes (`openecraft_core::item_numbers::TreePlace`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeTo {
    Before(String),
    After(String),
    ByNumber,
}

/// A node of the symbol or macro tree, or a macro, being dragged: the number it stands for.
struct DraggedNode(String);

/// What a row of the Insert center asks for.
pub enum Pick {
    Insert(Entry),
    Favorite(Entry),
    /// A favorite and the one to put it before (`None`: the end).
    MoveFavorite(String, Option<String>),
    /// A symbol of the project library and the one of its library to put it before (`None`: the end).
    MoveSymbol(String, Option<String>),
    /// An entry of the tree of the shipped symbols by its number, and where among those of its node.
    MoveInTree(String, TreeTo),
    /// The same for the macro tree: a category by its path, a macro by the place its category and name give.
    MoveMacro(String, TreeTo),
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
    /// The page macro is the page with the index, and those after it if it has several.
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
                } else if m.is_page() {
                    Done::Page(macros::insert_pages(prj, after, &m, &values)?.start)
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
                if !m.is_page() {
                    return Err(tr_fmt!("The macro {} does not hold a whole page", m.name));
                }
                if accept {
                    macros::accept_properties(prj, &m);
                }
                at = macros::insert_pages(prj, after, &m, &values)?.start;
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
    fn catalog_node<'a>(&self, ui: &mut egui::Ui, siblings: &'a [CatalogNode], index: usize, path: &[&'a str], macros: bool, pick: &mut Option<Pick>) {
        let searching = !self.center.query.trim().is_empty();
        let node = &siblings[index];
        let mut path = path.to_vec();
        path.push(&node.title);
        let shown = egui::CollapsingHeader::new(format!("{} ({})", node.title, node.count))
            .id_salt(("ic_node", &node.prefix))
            .default_open(node.initially_open)
            .open(searching.then_some(true))
            .show(ui, |ui| {
                for child in 0..node.children.len() {
                    self.catalog_node(ui, &node.children, child, &path, macros, pick);
                }
                self.numbered_rows(ui, &node.items, &path, pick);
            });
        // The nodes of the numbers of the shipped symbols, not a library or a set; the macro categories while all are shown.
        let movable = |n: &CatalogNode| if macros { !searching } else { n.is_symbol_group() };
        let moved = |number: String, to: TreeTo| if macros { Pick::MoveMacro(number, to) } else { Pick::MoveInTree(number, to) };
        if !movable(node) {
            return;
        }
        let r = shown.header_response.interact(egui::Sense::click_and_drag());
        r.dnd_set_drag_payload(DraggedNode(node.prefix.clone()));
        let fits = |d: &DraggedNode| d.0 != node.prefix && siblings.iter().any(|n| n.prefix == d.0);
        if r.dnd_hover_payload::<DraggedNode>().is_some_and(|d| fits(&d)) {
            let after = drop_line(ui, r.rect);
            if let Some(d) = dropped::<DraggedNode>(&r) {
                let onto = node.prefix.clone();
                *pick = Some(moved(d.0.clone(), if after { TreeTo::After(onto) } else { TreeTo::Before(onto) }));
            }
        }
        let beside = |i: Option<usize>| i.and_then(|i| siblings.get(i)).filter(|n| movable(n)).map(|n| n.prefix.clone());
        r.context_menu(|ui| self.tree_move_buttons(ui, &node.prefix, beside(index.checked_sub(1)), beside(Some(index + 1)), macros, pick));
    }

    /// Move up, Move down and Sort by number for the entry `number` of the symbol or macro tree between the entries shown `above` and `below`.
    fn tree_move_buttons(&self, ui: &mut egui::Ui, number: &str, above: Option<String>, below: Option<String>, macros: bool, pick: &mut Option<Pick>) {
        let ordered = if macros { !self.macro_lib.order.is_empty() } else { self.prj.library_numbering_scheme("symbol").is_some_and(|s| !s.order.is_empty()) };
        for (title, to) in [(tr("Move up"), above.map(TreeTo::Before)), (tr("Move down"), below.map(TreeTo::After)), (tr("Sort by number"), ordered.then_some(TreeTo::ByNumber))] {
            if ui.add_enabled(to.is_some(), egui::Button::new(title)).clicked() {
                *pick = to.map(|to| if macros { Pick::MoveMacro(number.to_string(), to) } else { Pick::MoveInTree(number.to_string(), to) });
                ui.close();
            }
        }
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
                                    let payload = PlacePayload { symbol, tag: String::new(), label: String::new(), pins: Vec::new(), stored: 0 };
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
                if let (Entry::Symbol(onto), Some(_)) = (e, number) {
                    let moved = |d: &PlacePayload| self.beside(d.symbol, onto, false).is_some() && (0..len).any(|i| entry(i).0.symbol_key(self.prj) == Some(d.symbol));
                    if lbl.dnd_hover_payload::<PlacePayload>().is_some_and(|d| moved(&d)) {
                        let after = drop_line(ui, lbl.rect);
                        if let Some(d) = dropped::<PlacePayload>(&lbl) {
                            *pick = self.beside(d.symbol, onto, after);
                        }
                    }
                }
                let macro_place = number.and_then(|_| self.macro_place(e));
                if let Some(onto) = &macro_place {
                    let r = lbl.interact(egui::Sense::click_and_drag());
                    r.dnd_set_drag_payload(DraggedNode(onto.clone()));
                    let fits = |d: &DraggedNode| d.0 != *onto && (0..len).any(|i| self.macro_place(entry(i).0).is_some_and(|n| n == d.0));
                    if r.dnd_hover_payload::<DraggedNode>().is_some_and(|d| fits(&d)) {
                        let after = drop_line(ui, r.rect);
                        if let Some(d) = dropped::<DraggedNode>(&r) {
                            *pick = Some(Pick::MoveMacro(d.0.clone(), if after { TreeTo::After(onto.clone()) } else { TreeTo::Before(onto.clone()) }));
                        }
                    }
                }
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
                    if number.is_some() || matches!(e, Entry::Symbol(k) if k.starts_with(openecraft_core::symlib::PREFIX)) {
                        self.symbol_move_buttons(ui, e, len, |i| entry(i).0, pick);
                    }
                });
            });
        });
    }

    /// The move of the shipped symbol `moved` beside `onto`, another one of its node with a number of its own.
    fn beside(&self, moved: &str, onto: &str, after: bool) -> Option<Pick> {
        let number = |key| openecraft_core::item_schemes::symbol_number(key).map(ToString::to_string);
        let (moved, onto) = (number(moved)?, number(onto)?);
        (moved != onto).then_some(Pick::MoveInTree(moved, if after { TreeTo::After(onto) } else { TreeTo::Before(onto) }))
    }

    /// The number the macro tree places the macro `e` by; none during a search, which leaves entries of its category out.
    fn macro_place(&self, e: &Entry) -> Option<String> {
        let Entry::Macro(name) = e else { return None };
        let m = macros::find(self.prj, self.macro_lib, name).filter(|_| self.center.query.trim().is_empty())?;
        openecraft_core::item_numbers::macro_number(&m.category, &m.name).map(|n| n.to_string())
    }

    /// Move up and Move down in the context menu of `e`, a macro, a symbol of the project library or a shipped one of the tree: among the
    /// `len` entries shown with it, all of its library or node.
    fn symbol_move_buttons<'a>(&self, ui: &mut egui::Ui, e: &Entry, len: usize, entry: impl Fn(usize) -> &'a Entry, pick: &mut Option<Pick>) {
        if let Some(own) = self.macro_place(e) {
            let places: Vec<String> = (0..len).filter_map(|i| self.macro_place(entry(i))).collect();
            if let Some(at) = places.iter().position(|p| *p == own) {
                self.tree_move_buttons(ui, &own, at.checked_sub(1).map(|i| places[i].clone()), places.get(at + 1).cloned(), true, pick);
            }
        }
        let Entry::Symbol(key) = e else { return };
        if !key.starts_with(openecraft_core::symlib::PREFIX) {
            let number = |i: usize| match entry(i) {
                Entry::Symbol(k) => openecraft_core::item_schemes::symbol_number(k).map(ToString::to_string),
                _ => None,
            };
            let mut numbers: Vec<String> = (0..len).filter_map(number).collect();
            numbers.dedup();
            let own = openecraft_core::item_schemes::symbol_number(key).map(ToString::to_string);
            if let Some(at) = own.and_then(|own| numbers.iter().position(|n| *n == own)) {
                let beside = |i: Option<usize>| i.and_then(|i| numbers.get(i)).cloned();
                self.tree_move_buttons(ui, &numbers[at], beside(at.checked_sub(1)), beside(Some(at + 1)), false, pick);
            }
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
                                let payload = PlacePayload { symbol, tag: String::new(), label: String::new(), pins: Vec::new(), stored: 0 };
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
            let r = icons::button(ui, Icon::Dots, tr("Sections and favorites"));
            egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                for (key, title) in SECTIONS {
                    let mut on = st.center.shows(key);
                    if ui.checkbox(&mut on, tr(title)).on_hover_text(tr("A search also finds the entries of hidden sections.")).changed() {
                        if on {
                            st.center.hidden.remove(key);
                        } else {
                            st.center.hidden.insert(key.into());
                        }
                    }
                }
                ui.horizontal(|ui| {
                    let label = ui.label(tr("Number of recently used entries"));
                    let mut count = st.center.recent_shown();
                    if ui.add(egui::DragValue::new(&mut count).range(1..=RECENT).clamp_existing_to_range(false)).labelled_by(label.id).changed() {
                        st.center.recent_shown = Some(count);
                    }
                });
                ui.separator();
                ui.checkbox(&mut st.center.all_functions, tr("Place all functions of a device")).on_hover_text(tr("After the first symbol of a device each click places its next function (contacts, further poles); Esc ends it"));
                ui.separator();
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
                ui.add(egui::TextEdit::singleline(&mut st.center.query).hint_text(tr("Search (* and ? as placeholders)…")).desired_width(w)).on_hover_text(tr("All words must be found; AND, OR and NOT in capitals, texts in quotes, * and ? as placeholders"));
            });
        });
    });
    let entries = Entries { prj: &session.prj, macro_lib, parts_db, center: st.center, placing };
    let searching = !entries.center.query.trim().is_empty();
    // A search looks through all sections; a hidden one is shown while it has something found.
    let shows = |key: &str, found: usize| entries.center.shows(key) || searching && found > 0;
    let (mut empty, mut show_all) = (true, false);
    egui::ScrollArea::vertical().id_salt("insert_center").auto_shrink([false, false]).show(ui, |ui| {
        if !searching {
            let resolves = |e: &Entry| entries.offered(e) && entries.entry_texts(e).is_some();
            let favorites = entries.center.shown_favorites(resolves);
            let recent: Vec<Entry> = entries.center.recent().into_iter().filter(resolves).take(entries.center.recent_shown()).collect();
            for (key, title, list, moves) in [("favorites", tr("Favorites"), favorites, Moves::Favorites), ("recent", tr("Recently used"), recent, Moves::None)] {
                if list.is_empty() || !entries.center.shows(key) {
                    continue;
                }
                empty = false;
                egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt(("ic_section", key)).default_open(true).show(ui, |ui| {
                    entries.entry_tiles(ui, list.len(), |i| &list[i], moves, &mut pick);
                });
            }
        }
        // Symbols: the user's libraries, then the built-in symbols by their item numbers.
        if searching || entries.center.shows("symbols") {
            let groups = st.catalog.get(&session.prj, parts_db, entries.center);
            if shows("symbols", groups.len()) {
                empty = false;
                egui::CollapsingHeader::new(RichText::new(tr("Symbols")).strong()).id_salt("ic_symbols").default_open(true).open(searching.then_some(true)).show(ui, |ui| {
                    for i in 0..groups.len() {
                        entries.catalog_node(ui, &groups, i, &[], false, &mut pick);
                    }
                });
            }
        }
        // Macros of the project and of the macro library by their category paths.
        let macros = st.catalog.macros(&macros::available(&session.prj, macro_lib), &macro_lib.order, entries.center);
        let count = macros.count;
        if shows("macros", count) {
            empty = false;
            egui::CollapsingHeader::new(RichText::new(tr_fmt!("Macros ({})", count)).strong()).id_salt("ic_macros").open(searching.then_some(count > 0)).show(ui, |ui| {
                for i in 0..macros.children.len() {
                    entries.catalog_node(ui, &macros.children, i, &[], true, &mut pick);
                }
                entries.numbered_rows(ui, &macros.items, &[], &mut pick);
                if count == 0 {
                    ui.weak(tr("(no entries)"));
                }
            });
        }
        // Devices: parts with function templates (the first function is placed).
        let mut devices: Vec<Entry> = Vec::new();
        let mut found = 0;
        let listed = searching || entries.center.shows("devices");
        for p in session.prj.parts.iter().chain(parts_db.summaries().iter()).filter(|_| listed) {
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
        // Hidden, the section still offers the representations of a part chosen in the favorites or a search.
        if shows("devices", found) || entries.center.variant_part.is_some() {
            empty = false;
            let title = if listed { tr_fmt!("Devices ({})", found) } else { tr("Devices").to_string() };
            let header = egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt("ic_devices").default_open(true).open(searching.then_some(!devices.is_empty()));
            header.show(ui, |ui| {
                if listed {
                    ui.weak(tr("Parts with functions: the device gets the part, its first function is placed."));
                }
                entries.entry_rows(ui, &devices, &mut pick);
                if let Some(part) = entries.center.variant_part.as_ref().and_then(|n| parts::lookup(&session.prj, Some(parts_db), n)) {
                    ui.separator();
                    let plc = part.eplan_variants.iter().any(|v| !v["symbol"]["plc_channel"].is_null());
                    egui::CollapsingHeader::new(tr("Representations")).id_salt(("variants",&part.number)).default_open(!plc).show(ui,|ui| {
                        if let Some(key) = representations::show(ui, session, part) {
                            pick = Some(Pick::Variant(part.number.clone(), key));
                        }
                    });
                }
                if found > devices.len() {
                    ui.colored_label(crate::style::warning(), tr_fmt!("{} of {} devices shown – refine the search", devices.len(), found));
                }
            });
        }
        // Unplaced functions of the project.
        st.unplaced.show(ui.ctx(), session, parts_db);
        let unplaced: Vec<_> = st.unplaced.entries()
            .filter(|u| !searching || entries.center.matches(&[&u.tag, &u.title, &u.label])).collect();
        if shows("unplaced", unplaced.len()) {
            empty = false;
            let header = egui::CollapsingHeader::new(RichText::new(tr_fmt!("Unplaced ({})", unplaced.len())).strong()).id_salt("ic_unplaced").open(searching.then_some(!unplaced.is_empty()));
            header.show(ui, |ui| {
                ui.weak(tr("Drag an entry into the page, or click it and then click into the page."));
                visible_rows(ui, ui.spacing().interact_size.y, unplaced.len(), |ui, index| {
                    let u = unplaced[index];
                    let payload = super::unplaced_pane::payload(u);
                    let r = drag_source(ui, ui.make_persistent_id(("ic_unplaced", &u.tag, &u.title, u.id)), payload, |ui| ui.link(format!("{}  {}", u.tag, u.title)));
                    if r.clicked() {
                        pick = Some(Pick::Unplaced(u.clone()));
                    }
                });
            });
        }
        if empty {
            ui.weak(if searching { tr("(no entries)") } else { tr("Nothing to show: the other sections are hidden.") });
            show_all = !searching && ui.button(tr("Show all sections")).clicked();
        }
    });
    if show_all {
        st.center.hidden.clear();
    }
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
