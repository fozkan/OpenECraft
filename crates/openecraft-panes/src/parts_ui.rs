//! Parts management window and part selection dialog. The part widgets are shared
//! with the parts manager (`openecraft_ui::part_editor`).

use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_analysis::bill::places::{At, Counted, Place};
use openecraft_core::issue::Issue;
use openecraft_core::model::{unreadable::unknown, Project};
use openecraft_core::parts::{self, Part, PartFilter, PartsDb};
use openecraft_core::store::parts_index::Narrowing;
use openecraft_core::strips::{self, area_parts};
use egui::{vec2, RichText};
use openecraft_ui::client::{FileUse, Reply, ServerClient};
use openecraft_ui::part_editor::{self as pe, EditorState, ModelKind, PartTab};
use openecraft_ui::links;
use openecraft_ui::portal::{self, Browser, BrowserEvent};
use openecraft_ui::ui_kit::{card, toolbar};
use openecraft_ui::row_menu;

mod bulk;
mod compare;

/// The data portal browser, with the front views of the EPLAN macros of its parts.
fn browser() -> Browser {
    let mut browser = Browser::new();
    browser.front_view = Some(openecraft_core::symlib::front_views());
    browser
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Database,
    Project,
}

/// Requests the application has to carry out (file dialogs, messages).
pub enum PartsAction {
    Import,
    /// Pick a 2D / 3D model file for the selected part.
    ImportModel(ModelKind),
    Export { name: String, filter: (&'static str, &'static str), content: String },
    /// A file downloaded from the data portal.
    SaveFile { name: String, data: Vec<u8> },
    /// The company's form library (JSON) of the parts server.
    ImportForms(String),
    /// A macro library (JSON) downloaded from the data portal.
    ImportMacros(String),
    Message(String),
    /// Open the symbol (key) of the project in the symbol editor.
    EditSymbol(String),
    /// Choose the class of the part `number` of the project or the database.
    ChooseClass { number: String, in_project: bool },
    /// Reset the parts database: a new empty parts folder, or the example catalog where no
    /// parts folder keeps it.
    ResetDatabase,
}

/// Where the part dropped onto a page comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum DropSource {
    /// In the project or the parts database: placed at once.
    Local,
    /// Only in the example catalog: copied into the parts database first.
    Catalog,
    /// Neither: downloaded from the parts server into the parts database first.
    Server,
}

/// The parts of `list` the tree filters: those of the project through its search index.
/// The parts of `source` as far as they are known without reading them ([`PartsDb::summaries`]).
fn listed<'a>(source: Source, db: &'a PartsDb, prj: &'a Project) -> &'a [Part] {
    match source {
        Source::Database => db.summaries(),
        Source::Project => &prj.parts,
    }
}

/// The open messages of the project check about its parts, by part number.
pub fn part_marks(issues: &[Issue]) -> pe::PartMarks {
    let mut marks = pe::PartMarks::new();
    for i in issues.iter().filter(|i| !i.accepted) {
        for number in &i.parts {
            let mark = marks.entry(number.clone()).or_insert((i.severity, Vec::new()));
            mark.0 = mark.0.min(i.severity);
            mark.1.push(i.message());
        }
    }
    marks
}

/// Adds `part` to the parts of `source`.
fn add(source: Source, db: &mut PartsDb, prj: &mut Project, part: Part) {
    match source {
        Source::Database => db.push(part),
        Source::Project => prj.parts.push(part),
    }
}

fn tree_parts<'a>(source: Source, index: Option<&Narrowing>, text: &str, list: &'a [Part]) -> Vec<&'a Part> {
    match (source, index) {
        (Source::Project, Some(index)) => index.filter_text(text, list),
        _ => list.iter().collect(),
    }
}

/// The category tree of the user that orders the part trees (roadmap F27B.9).
pub fn categories() -> openecraft_parts::CategoryOrder {
    openecraft_parts::CategoryOrder::parse(&openecraft_core::settings::part_categories())
}

/// Where a dropped part comes from (project parts, parts database, example catalog,
/// else the parts server).
pub fn drop_source(prj: &Project, db: &PartsDb, number: &str) -> DropSource {
    if parts::lookup(prj, Some(db), number).is_some() {
        DropSource::Local
    } else if parts::catalog().iter().any(|p| p.number == number) {
        DropSource::Catalog
    } else {
        DropSource::Server
    }
}

/// A part dropped onto a page that is downloaded from the parts server first: the page
/// (its id) and the place, both kept until the part has arrived. Without them the part was picked up in a list and
/// follows the pointer once it is there.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingDrop {
    pub number: String,
    pub to: Option<(u64, openecraft_core::geom::P)>,
    /// The accessories asked for last ([`parts::unknown_accessories`]): not asked again when the server lacks them.
    pub asked: Vec<String>,
}

/// Id of the part selection window.
const SELECTOR: &str = "part_selection";

/// The terminals of a strip a part is chosen for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalScope {
    /// Their symbols; none: the whole strip.
    pub ids: Option<Vec<u64>>,
    pub count: usize,
    /// What the part selection calls them, such as `-X1:4`.
    pub name: String,
}

struct SelectRequest {
    tag: String,
    /// The part is for this place of the bill of materials, no device; `tag` is its title.
    place: Option<Box<Place>>,
    /// The part is for these terminals of the strip `tag`, not for the device.
    terminals: Option<TerminalScope>,
    /// The assigned part the chosen one replaces; `None` adds it to the device.
    replace: Option<String>,
    /// The main terminal whose area of the terminal strip `tag` gets the part, instead of the whole device.
    area: Option<u64>,
}

/// The part chosen in the part selection: `number` for the device `tag`, in place of its part
/// `replace` or beside its parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub tag: String,
    /// The place without a device it is for.
    pub place: Option<At>,
    /// The terminals of the strip `tag` it is for; none: for the device.
    pub terminals: Option<TerminalScope>,
    pub number: String,
    pub replace: Option<String>,
    /// The optional accessories and accessory lists chosen with the part.
    pub accessories: Vec<String>,
    /// The main terminal whose area gets the part, and whether its terminals take the connection point designations.
    pub area: Option<(u64, bool)>,
}

/// What the part selection knows of the area it chooses a part for.
struct AreaWish {
    /// The terminals of the area.
    title: String,
    wanted: area_parts::Wanted,
}

/// The area of `strip` that begins at terminal `id`, `None` once there is none.
fn area_wish(prj: &Project, strip: &str, id: u64) -> Option<AreaWish> {
    let area = area_parts::area_from(prj, strip, id).ok()?;
    let title = match area.terminals.as_slice() {
        [one] => tr_fmt!("Area {}", one.key),
        [first, .., last] => tr_fmt!("Area {} to {}", first.key, last.key),
        [] => return None,
    };
    Some(AreaWish { title, wanted: area_parts::wanted(prj, &area) })
}

/// The accessories of the marked part `part` in the part selection: the required ones, which come with it, and the
/// optional ones to choose, an accessory list as a whole or one by one.
fn offered_accessories(ui: &mut egui::Ui, prj: &Project, db: &PartsDb, tag: &str, part: &Part, chosen: &mut std::collections::BTreeSet<String>) {
    let part = parts::find_part(prj, Some(db), &part.number).map_or_else(|| part.clone(), std::borrow::Cow::into_owned);
    let offered = parts::accessories_offered(prj, Some(db), &part);
    if offered.is_empty() {
        return;
    }
    // A further unit of a part the device has brings none.
    let adds = parts::adds_required_accessories(prj) && parts::main_row(prj, tag, &part.number).is_none();
    // The accessories of a required list that is inserted complete come with it.
    let complete = |p: &Part| part.required_accessories.contains(&p.number) && p.accessory_list == parts::AccessoryList::Complete;
    let within: Vec<&str> = offered.iter().filter(|p| complete(p)).flat_map(|l| l.components.iter().map(|c| c.number.as_str())).collect();
    egui::CollapsingHeader::new(tr("Accessories")).id_salt("sel_accessories").default_open(true).show(ui, |ui| {
        for a in &offered {
            let list = a.is_accessory_list();
            let comes = adds && (complete(a) || within.contains(&a.number.as_str()) || (!list && part.required_accessories.contains(&a.number)));
            let text = if list { tr_fmt!("Whole accessory list: {}", a.description) } else { format!("{}  ({})", a.number, a.description) };
            let mut on = comes || chosen.contains(&a.number);
            let hint = if comes { tr("Required: it comes with the part") } else { tr("Added to the device with the part") };
            if ui.add_enabled(!comes, egui::Checkbox::new(&mut on, text)).on_hover_text(hint).on_disabled_hover_text(hint).changed() {
                if on {
                    chosen.insert(a.number.clone());
                } else {
                    chosen.remove(&a.number);
                }
            }
        }
    });
    ui.separator();
}

/// A destructive parts action waiting for its confirmation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirm {
    /// Reset the parts database to the example catalog.
    ResetDatabase,
    /// Delete the checked parts.
    DeleteChecked,
}

pub struct PartsUi {
    pub open: bool,
    source: Source,
    pub filter: PartFilter,
    selected: Option<String>,
    /// Parts checked in the tree, for deleting several at once.
    checked_parts: std::collections::BTreeSet<String>,
    /// The list the parts were checked in.
    checked_source: Source,
    confirm: Option<Confirm>,
    /// What is done with the checked parts beside deleting them.
    bulk: bulk::Bulk,
    /// The project parts compared with the database, while it is shown.
    compare: Option<compare::Compare>,
    /// The number of the open project the pane showed last.
    project: u32,
    editor: EditorState,
    /// The symbols `editor.function_symbols` was made of.
    function_symbols: Option<openecraft_core::symlib::Symbols>,
    select: Option<SelectRequest>,
    sel_filter: PartFilter,
    sel_matching: bool,
    /// The terminals of an area take the connection point designations of the chosen part.
    sel_designations: bool,
    sel_part: Option<String>,
    /// The parts checked in the part selection, to compare them.
    candidates: bulk::Candidates,
    /// The accessories chosen with the part of `sel_accessories.0`.
    sel_accessories: (Option<String>, std::collections::BTreeSet<String>),
    /// Connection to the global parts server.
    pub server: ServerClient,
    show_server: bool,
    /// The list of manufacturers is shown.
    show_makers: bool,
    makers: openecraft_ui::manufacturers::State,
    /// Data portal window (search on the parts server).
    pub show_portal: bool,
    pub portal: Browser,
    /// The connection was checked once (it applies a sign-in saved on this computer).
    checked: bool,
    /// Part (source, number) that receives the next imported model.
    model_target: Option<(Source, String)>,
    /// No project is open (the welcome page): its parts and their actions are greyed out.
    pub no_project: bool,
    /// Why the parts of the project may not change: working sections keep them.
    pub kept: Option<String>,
    /// The parts database is kept in a parts folder: a reset starts a new one and keeps it.
    pub in_folder: bool,
    /// What the project check found about the parts of the project ([`part_marks`]).
    pub marks: pe::PartMarks,
    /// The JSON export takes the symbols the parts name along ([`openecraft_parts::symbol_copies`]).
    export_symbols: bool,
}

impl Default for PartsUi {
    fn default() -> Self {
        PartsUi {
            open: false,
            source: Source::Database,
            filter: PartFilter::default(),
            selected: None,
            checked_parts: Default::default(),
            checked_source: Source::Database,
            confirm: None,
            bulk: Default::default(),
            compare: None,
            project: 0,
            editor: EditorState { front_view: Some(openecraft_core::symlib::front_views()), variant_view: Some(openecraft_core::symlib::variant_views(pe::VARIANT_SIZE)), class_dialog: true, ..Default::default() },
            function_symbols: None,
            select: None,
            sel_filter: PartFilter::default(),
            sel_matching: true,
            sel_designations: true,
            sel_part: None,
            candidates: Default::default(),
            sel_accessories: Default::default(),
            server: ServerClient::default(),
            show_server: false,
            show_makers: false,
            makers: Default::default(),
            show_portal: false,
            portal: browser(),
            checked: false,
            model_target: None,
            no_project: false,
            kept: None,
            in_folder: false,
            marks: Default::default(),
            export_symbols: true,
        }
    }
}

impl PartsUi {
    /// Asks for a model of the part `number` of `source`: [`PartsUi::assign_model`] puts the model read next into it.
    pub fn ask_model(&mut self, source: Source, number: String) {
        self.model_target = Some((source, number));
    }

    /// Puts a model read from the file `name` (see [`pe::read_model`]) into the part it
    /// was requested for.
    pub fn assign_model(&mut self, name: &str, model: pe::Model, db: &mut PartsDb, prj: &mut Project) -> Result<String, String> {
        let (source, number) = self.model_target.take().ok_or("no part selected for the model")?;
        self.editor.offer_views(&number, &model);
        let assigned = match source {
            Source::Database => db.change(&number, |part| pe::assign_model(part, name, model)),
            Source::Project => prj.parts.iter_mut().find(|p| p.number == number).map(|part| pe::assign_model(part, name, model)),
        };
        assigned.ok_or(tr_fmt!("part {} not found", number))
    }

    /// Applies finished parts server requests (call every frame). Downloaded parts
    /// are merged into the database; downloaded files are handed to the application.
    pub fn poll_server(&mut self, ctx: &egui::Context, db: &mut PartsDb) -> Vec<PartsAction> {
        let mut actions = Vec::new();
        for reply in self.server.poll() {
            if self.server.read_only() && matches!(reply, Reply::Versions(_)) {
                self.portal.apply(&reply, &self.server.kind.update_candidates(db.summaries()));
            } else {
                self.portal.apply(&reply, db.summaries());
            }
            match reply {
                Reply::Parts(Ok(mut list)) => {
                    if self.server.read_only() {
                        // shortcut: the portal's answer has the built-in names already, so a short name removed or
                        // given to another manufacturer keeps its built-in one; pass the list to `eplan::part` then.
                        list.parts.iter_mut().for_each(|p| db.manufacturers.enter(p));
                    } else {
                        // The parts may carry names only the list of the server knows.
                        self.server.manufacturers(ctx);
                    }
                    let n = list.parts.len();
                    let (added, updated) = db.merge(list.parts);
                    self.server.status = tr_fmt!("Downloaded {} parts (revision {}): {} new, {} updated", n, list.revision, added, updated);
                }
                // As with the parts, the entries of the server replace the local ones and the others stay.
                Reply::Manufacturers(Ok(list)) => {
                    db.manufacturers.take_changes(&Default::default(), &list.unwrap_or_default());
                    continue;
                }
                Reply::File(name, FileUse::Save, Ok(data)) => actions.push(PartsAction::SaveFile { name, data }),
                Reply::File(name, FileUse::Macros, Ok(data)) => match String::from_utf8(data) {
                    Ok(text) => actions.push(PartsAction::ImportMacros(text)),
                    Err(_) => self.server.status = tr_fmt!("Not a macro file: {}", name),
                },
                Reply::SignedIn(Ok(_)) => self.server.favorites(ctx),
                Reply::AccessSignedIn(Ok(())) => self.server.check(ctx),
                Reply::Library(name, Ok(Some(json))) if name == openecraft_parts::api::FORMS_LIBRARY => actions.push(PartsAction::ImportForms(json)),
                _ => {}
            }
            // Searches and other background requests of the browser are not reported.
            if !self.show_portal || self.server.failed() {
                actions.push(PartsAction::Message(self.server.status.clone()));
            }
        }
        actions
    }

    /// The data portal window: faceted search on the parts server, adding parts to
    /// the database and the update check of the database.
    pub fn portal(&mut self, ui: &mut egui::Ui, db: &mut PartsDb) -> Vec<PartsAction> {
        let ctx = &ui.ctx().clone();
        let mut actions = Vec::new();
        if !self.checked {
            self.checked = true;
            self.server.check(ctx);
        }
        ui.scope(|ui| {
            toolbar(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if portal::kind_choice(ui, &mut self.server) {
                        self.portal = browser();
                    }
                    ui.label(tr("Server URL"));
                    let url_w = (ui.available_width() * 0.45).clamp(160.0, 280.0);
                    ui.add(egui::TextEdit::singleline(&mut self.server.url).desired_width(url_w));
                    if self.server.read_only() {
                        let (label, hint) = portal::token_texts(&self.server);
                        ui.label(label);
                        ui.add(egui::TextEdit::singleline(&mut self.server.token).password(true).desired_width(160.0).hint_text(hint)).on_hover_text(hint);
                        portal::shared_token_controls(ui, &mut self.server);
                    }
                    if ui.add_enabled(!self.server.busy(), egui::Button::new(tr("Test connection"))).clicked() {
                        self.server.check(ctx);
                        self.portal.refresh();
                    }
                });
            });
            ui.add_space(4.0);
            // Results are dragged from here onto a schematic page (imported on the drop).
            self.portal.drag_parts = true;
            if let Some(BrowserEvent::ApplyUpdates) = links::without_project(ctx, || portal::browser(ui, &mut self.portal, &mut self.server, db.summaries())) {
                if let Some(updates) = &self.portal.updates {
                    let given = self.portal.remote.iter().map(|p| p.number.clone()).collect();
                    let bases: Vec<Part> = self.portal.remote.iter().filter(|p| db.has_variants(&p.number)).filter_map(|p| db.get(&p.number).cloned()).collect();
                    let n = parts::portal::apply_updates(db.parts_mut(), &self.portal.remote, updates);
                    for old in bases {
                        if let Some(new) = db.get(&old.number).filter(|new| **new != old).cloned() {
                            db.follow_except(&old, &new, &given);
                        }
                    }
                    actions.push(PartsAction::Message(tr_fmt!("{} parts of the database updated – synchronize the project parts in parts management", n)));
                }
                self.portal.updates_applied();
            }
        });
        actions
    }

    /// Server URL, token and transfer buttons.
    fn server_panel(&mut self, ui: &mut egui::Ui, db: &PartsDb, prj: &Project, selected: Option<Part>) {
        let ctx = ui.ctx().clone();
        egui::Grid::new("server").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(tr("Server type"));
            if portal::kind_choice(ui, &mut self.server) {
                self.portal = browser();
            }
            ui.end_row();
            ui.label(tr("Server URL"));
            let input_w = (ui.available_width() - 120.0).clamp(160.0, 320.0);
            ui.add(egui::TextEdit::singleline(&mut self.server.url).desired_width(input_w));
            ui.end_row();
            let (label, hint) = portal::token_texts(&self.server);
            ui.label(label);
            ui.add(egui::TextEdit::singleline(&mut self.server.token).password(true).desired_width(input_w).hint_text(hint)).on_hover_text(hint);
            ui.end_row();
        });
        if !self.server.read_only() {
            ui.horizontal_wrapped(|ui| portal::account(ui, &mut self.server, &mut self.portal.user_name, &mut self.portal.password));
        }
        let busy = self.server.busy();
        // The EPLAN Data Portal is read in the data portal window.
        let full = !self.server.read_only();
        ui.horizontal_wrapped(|ui| {
            portal::shared_token_controls(ui, &mut self.server);
            if ui.add_enabled(!busy, egui::Button::new(tr("Test connection"))).clicked() {
                self.server.check(&ctx);
            }
            if ui.add_enabled_ui(!busy && full, |ui| icons::text_button(ui, Icon::Download, tr("Download into database"))).inner
                .on_hover_text(tr("Adds new parts and updates existing ones in the local parts database"))
                .clicked()
            {
                self.server.download(&ctx);
            }
            let upload_one = ui.add_enabled_ui(!busy && full && selected.is_some(), |ui| icons::text_button(ui, Icon::Upload, tr("Upload selected part"))).inner;
            if upload_one.clicked() {
                if let Some(mut p) = selected {
                    if self.source == Source::Project {
                        parts::copy_symbols(prj, &mut p, &openecraft_ui::io::today());
                    }
                    self.server.upload(&ctx, &[p]);
                }
            }
            if ui.add_enabled_ui(!busy && full && !db.is_empty(), |ui| icons::text_button(ui, Icon::Upload, &tr_fmt!("Upload database ({})", db.len()))).inner
                .on_hover_text(tr("Adds / replaces all parts of the local database on the server"))
                .clicked()
            {
                self.server.upload(&ctx, &db.to_vec());
            }
            if busy {
                ui.spinner();
            }
        });
        if !full {
            ui.weak(tr("The EPLAN Data Portal only offers searching and reading parts: open the data portal window to add its parts."));
        }
        if !self.server.status.is_empty() {
            let ok = !self.server.failed();
            let color = if ok { ui.visuals().text_color() } else { crate::style::error() };
            ui.label(RichText::new(&self.server.status).color(color));
        }
    }

    /// The parts of the project are filtered by a text: the search index of the parts helps.
    pub fn filters_project_text(&self) -> bool {
        self.source == Source::Project && !self.filter.text.is_empty()
    }

    /// Opens the management window with a part selected.
    pub fn show_part(&mut self, number: &str, in_project: bool) {
        self.open = true;
        self.source = if in_project { Source::Project } else { Source::Database };
        self.selected = Some(number.to_string());
    }

    /// The pane shows the open project of this number: a comparison of another one is closed.
    pub fn follow_project(&mut self, project: u32) {
        if self.project != project {
            self.project = project;
            self.forget_comparison();
        }
    }

    /// Another project came in the place of the one compared.
    pub fn forget_comparison(&mut self) {
        self.compare = None;
    }

    /// Opens the part selection dialog for a device, to add a part to it.
    pub fn select_for(&mut self, tag: &str) {
        self.open_selector(SelectRequest { tag: tag.to_string(), place: None, terminals: None, replace: None, area: None });
    }

    /// Opens the part selection dialog for a device, to replace its part `old`.
    pub fn replace_for(&mut self, tag: &str, old: &str) {
        self.open_selector(SelectRequest { tag: tag.to_string(), place: None, terminals: None, replace: Some(old.to_string()), area: None });
    }

    /// Opens the part selection dialog for a place in the panel layout or a cable, to replace its part `old`.
    pub fn replace_at(&mut self, place: Place, old: &str) {
        self.open_selector(SelectRequest { tag: place.title(), place: Some(Box::new(place)), terminals: None, replace: Some(old.to_string()), area: None });
    }

    /// Opens the part selection dialog for the area of the terminal strip `strip` that begins at main terminal `id`.
    pub fn select_for_area(&mut self, strip: &str, id: u64) {
        self.open_selector(SelectRequest { tag: strip.to_string(), place: None, terminals: None, replace: None, area: Some(id) });
    }

    /// Opens the part selection dialog for terminals of the strip `tag`.
    pub fn terminals_for(&mut self, tag: &str, terminals: TerminalScope) {
        self.open_selector(SelectRequest { tag: tag.to_string(), place: None, terminals: Some(terminals), replace: None, area: None });
    }

    fn open_selector(&mut self, request: SelectRequest) {
        self.select = Some(request);
        self.sel_part = None;
        self.candidates = Default::default();
    }

    /// The terminals the open part selection is for.
    pub fn terminals(&self) -> Option<&TerminalScope> {
        self.select.as_ref()?.terminals.as_ref()
    }

    /// The assigned part the open part selection replaces, if it replaces one.
    pub fn replacing(&self) -> Option<&str> {
        self.select.as_ref().and_then(|r| r.replace.as_deref())
    }

    /// `index`: the search index of the project's parts, which the filter text of the
    /// project's parts goes through.
    #[allow(clippy::too_many_lines)]
    pub fn manager(&mut self, ui: &mut egui::Ui, db: &mut PartsDb, prj: &mut Project, index: Option<&Narrowing>) -> Vec<PartsAction> {
        let mut actions = Vec::new();
        ui.scope(|ui| {
            // ---------------------------------------------------------- toolbar
            if self.no_project {
                self.source = Source::Database;
            }
            let project = !self.no_project;
            self.filter.makers.clone_from(&db.manufacturers);
            // It finds parts by the built-in manufacturers only.
            let index = index.filter(|_| db.manufacturers.is_built_in());
            toolbar(ui, |ui| {
                let menu = row_menu::actions(ui, "parts_mgr");
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.source, Source::Database, tr("🗄 Parts database"));
                    ui.add_enabled_ui(project, |ui| ui.selectable_value(&mut self.source, Source::Project, tr_fmt!("📁 Project parts ({})", prj.parts.len())))
                        .inner
                        .on_disabled_hover_text(tr("Open or create a project first"));
                    ui.separator();
                    self.keep_checked_of_source();
                    // The database lists its parts by their summaries: a part is read when it is
                    // copied or edited, never to draw the toolbar or the tree.
                    let source = self.source;
                    let shut = self.kept.clone().filter(|_| source == Source::Project);
                    let open = shut.is_none();
                    if let Some(why) = &shut {
                        ui.label(RichText::new("🔒").color(crate::style::lock())).on_hover_text(why);
                    }
                    if ui.add_enabled_ui(open, |ui| icons::text_button(ui, Icon::Plus, tr("New"))).inner.clicked() {
                        let number = parts::unique_number(listed(source, db, prj), "NEW.PART");
                        add(source, db, prj, Part { number: number.clone(), manufacturer: "NEW".into(), ..Default::default() });
                        self.selected = Some(number);
                        self.editor.tab = PartTab::General;
                    }
                    if icons::text_button(ui, Icon::Accessory, tr("New accessory list")).on_hover_text(tr("Accessories several parts share: the parts refer to the list, it is edited once")).clicked() {
                        let list = pe::new_accessory_list(parts::new_list_key());
                        self.selected = Some(list.number.clone());
                        self.editor.tab = PartTab::Accessories;
                        add(source, db, prj, list);
                    }
                    let selected = self.selected.clone().filter(|n| listed(source, db, prj).iter().any(|p| &p.number == n));
                    if ui.add_enabled_ui(open && selected.is_some(), |ui| icons::text_button(ui, Icon::Copy, tr("Copy"))).inner.clicked() {
                        self.copy_part(selected.as_deref().unwrap_or_default(), db, prj);
                    }
                    if self.checked_parts.is_empty() {
                        if ui.add_enabled_ui(open && selected.is_some(), |ui| icons::text_button(ui, Icon::Delete, tr("Delete"))).inner.clicked() {
                            let number = selected.unwrap_or_default();
                            match source {
                                Source::Database => {
                                    let mut first = true;
                                    db.retain(|p| p.number != number || !std::mem::take(&mut first));
                                }
                                Source::Project => {
                                    if let Some(at) = prj.parts.iter().position(|p| p.number == number) {
                                        prj.parts.remove(at);
                                    }
                                }
                            }
                            self.selected = None;
                        }
                    } else if ui
                        .add_enabled_ui(open, |ui| icons::text_button(ui, Icon::Delete, &tr_fmt!("Delete ({})", self.checked_parts.len())))
                        .inner
                        .on_hover_text(tr("Deletes every checked part"))
                        .clicked()
                    {
                        self.confirm = Some(Confirm::DeleteChecked);
                    }
                    self.bulk_buttons(ui, open, db, prj);
                    ui.separator();
                    self.extras_menu(ui, db, prj, project, &mut actions);
                    ui.separator();
                    ui.toggle_value(&mut self.show_makers, tr("Manufacturers")).on_hover_text(tr("The short and long names of the manufacturers and suppliers"));
                    ui.toggle_value(&mut self.show_server, tr("🌐 Parts server"))
                        .on_hover_text(tr("Exchange parts with a global parts database (openecraft-parts-server) or read the EPLAN Data Portal"));
                    ui.toggle_value(&mut self.show_portal, tr("🔎 Data portal"))
                        .on_hover_text(tr("Search the parts server by catalog, product group and technical data, add parts and check the database for updates"));
                });
                menu.end_actions(ui.ctx());
            });
            ui.add_space(6.0);
            self.confirm_bar(ui, db, prj, &mut actions);
            self.bulk_card(ui, db, prj, &mut actions);
            if !project {
                self.compare = None;
            }
            if self.compare.as_mut().is_some_and(|c| c.ui(ui, db, prj, self.kept.as_deref(), &mut actions)) {
                self.compare = None;
            }
            if self.show_makers {
                card(ui, |ui| openecraft_ui::manufacturers::manufacturers(ui, &mut db.manufacturers, &mut self.makers, 220.0, true));
                ui.add_space(6.0);
            }
            if self.show_server {
                let selected = self.selected.as_ref().and_then(|n| match self.source {
                    Source::Database => db.get(n).cloned(),
                    Source::Project => prj.parts.iter().find(|p| &p.number == n).cloned(),
                });
                card(ui, |ui| {
                    self.server_panel(ui, db, prj, selected);
                });
                ui.add_space(6.0);
            }

            // ---------------------------------------------------------- body
            let numbers = pe::KnownParts::of(db.summaries().iter().chain(&prj.parts));
            let source = self.source;
            egui::Panel::left("parts_tree_panel").resizable(true).default_size(280.0).size_range(180.0..=460.0).show(ui, |ui| {
                card(ui, |ui| {
                    let list = listed(source, db, prj);
                    let shown = pe::part_filter_narrowed(ui, "mgr", &list.iter().collect::<Vec<_>>(), &mut self.filter, |text| tree_parts(source, index, text, list));
                    ui.horizontal(|ui| {
                        if ui.button(tr("Check shown")).on_hover_text(tr("Checks every part the filter shows, to delete, compare or change them together")).clicked() {
                            self.checked_parts.extend(shown.iter().filter(|p| self.filter.matches(p)).map(|p| p.number.clone()));
                        }
                        if ui.add_enabled(!self.checked_parts.is_empty(), egui::Button::new(tr("Uncheck all"))).clicked() {
                            self.checked_parts.clear();
                        }
                        if !self.checked_parts.is_empty() {
                            ui.weak(tr_fmt!("{} checked", self.checked_parts.len()));
                        }
                    });
                    egui::ScrollArea::vertical().id_salt("ptree").auto_shrink([false, false]).show(ui, |ui| {
                        // Parts are dragged from here onto a schematic page.
                        let none = pe::PartMarks::new();
                        let marks = if source == Source::Project { &self.marks } else { &none };
                        pe::part_tree_checked(ui, "mgr", &shown, &self.filter, &categories(), &mut self.selected, true, Some(&mut self.checked_parts), marks);
                    });
                });
            });
            egui::CentralPanel::default().show(ui, |ui| {
                card(ui, |ui| {
                    let selected = self.selected.clone().unwrap_or_default();
                    let duplicate = listed(source, db, prj).iter().filter(|p| p.number == selected).count() > 1;
                    let before = (source == Source::Database && db.has_variants(&selected)).then(|| db.get(&selected).cloned()).flatten();
                    self.editor.symbols = (!self.no_project && self.editor.tab == PartTab::Graphics)
                        .then(|| prj.symbols.iter().filter(|s| s.key.starts_with("user:ema:")).map(|s| s.key.clone()).collect());
                    let table = prj.symbol_table();
                    if self.editor.tab == PartTab::Functions && !self.function_symbols.as_ref().is_some_and(|had| had.same_snapshot(&table)) {
                        self.editor.function_symbols = openecraft_core::parts::function_symbols(prj);
                        self.function_symbols = Some(table);
                    }
                    self.editor.project_part = source == Source::Project;
                    // Only the part shown in the editor is read.
                    let part = match source {
                        Source::Database => db.get_mut(&selected),
                        Source::Project => prj.parts.iter_mut().find(|p| p.number == selected),
                    };
                    let mut renamed = None;
                    match part.filter(|_| self.selected.is_some()) {
                        Some(part) => {
                            let why = self.kept.as_ref().filter(|_| source == Source::Project);
                            if let Some(why) = why {
                                ui.colored_label(crate::style::lock(), format!("🔒 {why}"));
                            }
                            self.editor.read_only = why.is_some();
                            let ctx = ui.ctx().clone();
                            let mut editor = || pe::part_editor(ui, part, &mut self.editor, &numbers, duplicate);
                            if let Some(kind) = if source == Source::Database { links::without_project(&ctx, editor) } else { editor() } {
                                self.model_target = Some((source, part.number.clone()));
                                actions.push(PartsAction::ImportModel(kind));
                            }
                            actions.extend(self.editor.edit_symbol.take().map(PartsAction::EditSymbol));
                            if std::mem::take(&mut self.editor.choose_class) {
                                actions.push(PartsAction::ChooseClass { number: part.number.clone(), in_project: source == Source::Project });
                            }
                            if part.number != selected {
                                self.selected = Some(part.number.clone());
                                renamed = (source == Source::Project).then(|| part.number.clone());
                            }
                        }
                        None => {
                            ui.weak(tr("Select a part in the tree or create a new one."));
                            ui.add_space(8.0);
                            match self.source {
                                Source::Database => ui.label(tr("The parts database is shared by all projects. Parts are copied into a project when they are assigned to a device.")),
                                Source::Project => ui.label(tr("Project parts are the copies stored in this project; they are used for the bill of materials and the project check.")),
                            };
                        }
                    }
                    if source == Source::Project {
                        actions.extend(self.symbol_copies(prj, self.selected.clone().as_deref().unwrap_or(&selected)).map(PartsAction::Message));
                    }
                    if let Some(to) = renamed {
                        unknown::carry(prj, &selected, &to);
                    }
                    if let Some(number) = self.selected.as_deref().filter(|_| source == Source::Database) {
                        // The variants of the part take what was changed.
                        if let Some((old, new)) = before.and_then(|old| Some((old, db.get(number)?.clone()))).filter(|(old, new)| old != new) {
                            db.follow(&old, &new);
                        }
                        // A base that is typed in counts once the field is left.
                        if ui.memory(|m| m.focused().is_none()) {
                            db.adopt(number);
                        }
                    }
                });
            });
        });
        actions
    }

    /// The Extras menu of parts management: import, export, synchronize, reset.
    fn extras_menu(&mut self, ui: &mut egui::Ui, db: &mut PartsDb, prj: &mut Project, project: bool, actions: &mut Vec<PartsAction>) {
        ui.menu_button(tr("Extras"), |ui| {
            if ui.button(tr("Import parts (CSV / JSON)…")).clicked() {
                actions.push(PartsAction::Import);
            }
            // Every part is read for an export, not to draw the menu.
            let source = self.source;
            let whole = |db: &PartsDb, prj: &Project| match source {
                Source::Database => db.to_vec(),
                Source::Project => prj.parts.clone(),
            };
            let base = if self.source == Source::Database { "parts_database" } else { "project_parts" };
            if ui.button(tr("Export as CSV…")).clicked() {
                actions.push(PartsAction::Export { name: format!("{base}.csv"), filter: ("CSV", "csv"), content: parts::to_csv(&whole(db, prj)) });
            }
            if ui.button(tr("Export as EPLAN parts XML…")).on_hover_text(tr("For the import into EPLAN parts management (P_ARTICLE_* attributes, texts in en_US)")).clicked() {
                actions.push(PartsAction::Export { name: format!("{base}.xml"), filter: ("XML", "xml"), content: openecraft_parts::to_eplan_xml_with(&whole(db, prj), &db.manufacturers) });
            }
            if ui.button(tr("Export as JSON…")).clicked() {
                let json = self.json_of(whole(db, prj), prj);
                actions.push(PartsAction::Export { name: format!("{base}.json"), filter: ("JSON", "json"), content: json });
            }
            ui.checkbox(&mut self.export_symbols, tr("Symbols in the JSON export")).on_hover_text(tr("The parts take the project symbols their functions name along, for projects that lack them"));
            ui.separator();
            ui.add_enabled_ui(project, |ui| {
                let (open, why) = (self.kept.is_none(), self.kept.as_deref().unwrap_or_default());
                if ui.button(tr("Compare project parts with the database…")).on_hover_text(tr("Lists what differs and takes over the fields you choose")).clicked() {
                    self.compare = Some(compare::Compare::new(prj, db));
                }
                if ui.button(tr("Transfer project parts to database")).on_hover_text(tr("Adds parts that only exist in the project to the database")).clicked() {
                    let n = parts::transfer_project_to_db(prj, db, &openecraft_ui::io::today());
                    actions.push(PartsAction::Message(tr_fmt!("{} parts added to the database", n)));
                }
                if ui.add_enabled(open, egui::Button::new(tr("Remove unused project parts"))).on_disabled_hover_text(why).clicked() {
                    let n = parts::purge_unused(prj);
                    actions.push(PartsAction::Message(tr_fmt!("{} unused project parts removed", n)));
                }
            });
            ui.separator();
            if ui
                .button(tr("Refresh example catalog parts (GEN.*)"))
                .on_hover_text(tr("Replaces the GEN.* parts in the database with the current example catalog (including models)"))
                .clicked()
            {
                let catalog = parts::default_catalog();
                let n = catalog.len();
                for p in catalog {
                    db.upsert(p);
                }
                db.sort();
                actions.push(PartsAction::Message(tr_fmt!("{} example catalog parts refreshed", n)));
            }
            let tip = if self.in_folder {
                tr("Starts a new empty parts database in a parts folder of its own, e.g. after importing a huge database; the current one stays in its folder")
            } else {
                tr("Drops every part of the database and restores the example catalog, e.g. after importing a huge database")
            };
            if self.source == Source::Database && ui.button(tr("Reset parts database…")).on_hover_text(tip).clicked() {
                self.confirm = Some(Confirm::ResetDatabase);
            }
            if ui.button(tr("Add missing parts of the example catalog")).clicked() {
                let mut n = 0;
                for p in parts::default_catalog() {
                    if db.get(&p.number).is_none() {
                        db.push(p);
                        n += 1;
                    }
                }
                actions.push(PartsAction::Message(tr_fmt!("{} catalog parts added", n)));
            }
        });
    }

    /// The JSON export of `list`, the parts of the database or the project.
    fn json_of(&self, mut list: Vec<Part>, prj: &Project) -> String {
        for p in &mut list {
            match self.source {
                _ if !self.export_symbols => p.symbols.clear(),
                Source::Project => parts::copy_symbols(prj, p, &openecraft_ui::io::today()),
                Source::Database => {}
            }
        }
        serde_json::to_string_pretty(&PartsDb::new(list)).unwrap_or_default()
    }

    /// Does what the part editor asks for the copies of symbols in the part `number` of the project; gives why it cannot.
    fn symbol_copies(&mut self, prj: &mut Project, number: &str) -> Option<String> {
        match self.editor.symbol_copies.take()? {
            pe::SymbolCopies::Make => {
                let at = prj.parts.iter().position(|p| p.number == number)?;
                let mut part = prj.parts[at].clone();
                parts::copy_symbols(prj, &mut part, &openecraft_ui::io::today());
                prj.parts[at] = part;
                None
            }
            pe::SymbolCopies::Use(clash) => parts::use_symbols(prj, number, clash).err(),
        }
    }

    /// Unchecks the parts when the list shown (database or project parts) is another one than the one they were
    /// checked in, so that a bulk delete only takes parts checked in the list it deletes from.
    fn keep_checked_of_source(&mut self) {
        if self.checked_source != self.source {
            self.checked_parts.clear();
            self.checked_source = self.source;
            if self.confirm == Some(Confirm::DeleteChecked) {
                self.confirm = None;
            }
        }
    }

    /// Deletes the checked parts from the list shown. Returns how many were deleted.
    fn delete_checked(&mut self, db: &mut PartsDb, prj: &mut Project) -> usize {
        self.keep_checked_of_source();
        let checked = &self.checked_parts;
        let (before, after) = match self.source {
            Source::Database => (db.len(), {
                db.retain(|p| !checked.contains(&p.number));
                db.len()
            }),
            Source::Project => (prj.parts.len(), {
                prj.parts.retain(|p| !checked.contains(&p.number));
                prj.parts.len()
            }),
        };
        if self.selected.as_ref().is_some_and(|n| self.checked_parts.contains(n)) {
            self.selected = None;
        }
        self.checked_parts.clear();
        before - after
    }

    /// The confirmation of a destructive parts action (reset, bulk delete), drawn in the pane under its toolbar: the
    /// pane draws on a copy of the project, and a click outside its rect would not make the change an edit
    /// (`view_may_edit`).
    fn confirm_bar(&mut self, ui: &mut egui::Ui, db: &mut PartsDb, prj: &mut Project, actions: &mut Vec<PartsAction>) {
        let Some(confirm) = self.confirm else { return };
        let mut answer = None;
        card(ui, |ui| {
            match confirm {
                Confirm::ResetDatabase if self.in_folder => {
                    ui.label(tr_fmt!("Start a new empty parts database? Its {} parts stay in the parts folder of this one.", db.len()));
                    ui.weak(tr("Settings › Parts database switches back to it."));
                }
                Confirm::ResetDatabase => {
                    ui.label(tr_fmt!("Reset the parts database? Its {} parts are dropped and the example catalog is restored.", db.len()));
                    ui.weak(tr("Parts already copied into projects stay there. This cannot be undone."));
                }
                Confirm::DeleteChecked => {
                    ui.label(tr_fmt!("Delete the {} checked parts?", self.checked_parts.len()));
                    // Project parts are an edit of the project, which Undo takes back.
                    if self.source == Source::Database {
                        ui.weak(tr("This cannot be undone."));
                    }
                }
            }
            ui.horizontal(|ui| {
                let label = match confirm {
                    Confirm::ResetDatabase => tr("Reset database"),
                    Confirm::DeleteChecked => tr("Delete"),
                };
                if ui.button(label).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
            });
        });
        ui.add_space(6.0);
        let Some(yes) = answer else { return };
        self.confirm = None;
        if !yes {
            return;
        }
        match confirm {
            Confirm::ResetDatabase => {
                self.selected = None;
                self.checked_parts.clear();
                actions.push(PartsAction::ResetDatabase);
            }
            Confirm::DeleteChecked => {
                let n = self.delete_checked(db, prj);
                actions.push(PartsAction::Message(tr_fmt!("{} parts deleted", n)));
            }
        }
    }

    /// Whether the part selection of [`PartsUi::selector`] is open: closed, it draws and changes nothing.
    pub fn selector_open(&self) -> bool {
        self.select.is_some()
    }

    /// Part selection dialog for a device: gives the part chosen to add to it or to replace one of its parts with.
    #[allow(clippy::too_many_lines)]
    pub fn selector(&mut self, ctx: &egui::Context, db: &PartsDb, prj: &Project) -> Option<Choice> {
        let req = self.select.as_ref()?;
        let tag = req.tag.clone();
        let terminals = req.terminals.clone();
        let mut replace = req.replace.clone();
        let place = req.place.as_ref().map(|p| p.at);
        // For a place the parts of the product group of the one it has, for a rail or a duct of its subgroup.
        let old = req.place.as_ref().and(req.replace.as_ref()).and_then(|old| parts::find_part(prj, Some(db), old));
        let profile = req.place.as_ref().is_some_and(|p| p.counted == Counted::Length);
        let same_kind = |p: &Part| match (place, &old) {
            (Some(At::Cable(_)), _) => p.group == "Cables",
            (Some(_), Some(old)) => p.group == old.group && (!profile || p.subgroup == old.subgroup),
            _ => true,
        };
        let area = req.area;
        let wish = area.and_then(|id| area_wish(prj, &tag, id));
        if area.is_some() && wish.is_none() {
            // The terminal is gone, or the strip does without main terminals now.
            self.select = None;
            return None;
        }
        // The parts assigned to the device, each once: one of them can be replaced.
        let mut assigned: Vec<&str> = Vec::new();
        for r in prj.devices.get(&tag).map(|d| d.parts.as_slice()).unwrap_or_default() {
            if !assigned.contains(&r.number.as_str()) {
                assigned.push(&r.number);
            }
        }
        self.sel_filter.makers.clone_from(&db.manufacturers);
        let mut open = true;
        let mut chosen: Option<String> = None;
        // Database parts plus parts that exist only in the project, by reference:
        // cloning the whole database every frame is what a huge import makes hurt.
        let mut all: Vec<&Part> = db.iter().filter(|p| !p.is_accessory_list()).collect();
        for p in prj.parts.iter().filter(|p| !p.is_accessory_list()) {
            if db.get(&p.number).is_none() {
                all.push(p);
            }
        }
        // Another part marked: its accessories are chosen anew.
        if self.sel_accessories.0 != self.sel_part {
            self.sel_accessories = (self.sel_part.clone(), Default::default());
        }
        let placed = parts::placed_functions(prj, &tag);
        let main = parts::main_kind(prj, &tag);
        // The list takes the room left between the rows above and below it: sized from the
        // available height, the window grew by those rows every frame up to the screen.
        let title = wish.as_ref().map_or_else(|| terminals.as_ref().map_or(&tag, |t| &t.name).clone(), |w| format!("{tag}: {}", w.title));
        let window = egui::Window::new(tr_fmt!("Part selection – {}", title)).id(egui::Id::unique(SELECTOR));
        // Bounded like the floating panes, so that its title bar and close button stay on screen.
        let screen = ctx.content_rect();
        let max = vec2(screen.width() * 0.95, screen.height() * 0.9);
        window.open(&mut open).default_size([760.0, 480.0]).max_size(max).constrain(true).collapsible(false).show(ctx, |ui| {
            egui::Panel::top("sel_options").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let hint = if wish.is_some() { tr("Only terminal parts whose function templates fit the terminals of the area") } else { tr("Only parts whose function template provides the device's main function") };
                    // A place in the layout or a cable has no function to fit.
                    if place.is_none() {
                        ui.checkbox(&mut self.sel_matching, tr("Device selection")).on_hover_text(hint);
                    }
                    if wish.is_some() {
                        ui.checkbox(&mut self.sel_designations, tr("Take over the connection point designations"))
                            .on_hover_text(tr("The terminals of the area get the connection point designations of the function templates they fill"));
                    } else if place.is_none() && terminals.is_none() && (!assigned.is_empty() || replace.is_some()) {
                        ui.separator();
                        let mode = |r: &Option<String>| r.as_ref().map_or_else(|| tr("Add to the device's parts").to_string(), |n| tr_fmt!("Replace {}", n));
                        egui::ComboBox::from_id_salt("sel_replace")
                            .selected_text(mode(&replace))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut replace, None, mode(&None));
                                for n in &assigned {
                                    let n = Some(n.to_string());
                                    let text = mode(&n);
                                    ui.selectable_value(&mut replace, n, text);
                                }
                            })
                            .response
                            .on_hover_text(tr("Whether the chosen part is added to the device or replaces one of its parts"));
                    }
                    if place.is_none() {
                        ui.separator();
                    }
                    self.candidates.button(ui);
                });
            });
            egui::Panel::bottom("sel_buttons").show(ui, |ui| {
                ui.horizontal(|ui| {
                    let button = |ui: &mut egui::Ui| match (&terminals, &replace) {
                        _ if wish.is_some() => icons::text_button(ui, Icon::Check, tr("Assign to the area")),
                        (Some(t), _) if t.ids.is_none() => icons::text_button(ui, Icon::Check, tr("Use for the whole strip")),
                        (Some(t), _) if t.count == 1 => icons::text_button(ui, Icon::Check, tr("Use for this terminal")),
                        (Some(t), _) => icons::text_button(ui, Icon::Check, &tr_fmt!("Use for {} terminals", t.count)),
                        (None, Some(old)) => icons::text_button(ui, Icon::ReplaceSymbol, &tr_fmt!("Replace {}", old)),
                        (None, None) => icons::text_button(ui, Icon::Check, tr("Add to device")),
                    };
                    if ui.add_enabled_ui(self.sel_part.is_some(), button).inner.clicked() {
                        chosen = self.sel_part.clone();
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        self.select = None;
                    }
                });
            });
            egui::CentralPanel::default().show(ui, |ui| {
                let shown: Vec<&Part> = all
                    .iter()
                    .copied()
                    .filter(|p| same_kind(p))
                    .filter(|p| match &wish {
                        // Any other part would be refused.
                        Some(w) => if self.sel_matching { w.wanted.fits(p).is_ok() } else { strips::is_terminal_part(p) },
                        None => !self.sel_matching || place.is_some() || placed.is_empty() || parts::fits_device(p, &placed, main),
                    })
                    .collect();
                let h = ui.available_height();
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(vec2(300.0, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                        pe::part_filter(ui, "sel", &shown, &mut self.sel_filter);
                        egui::ScrollArea::vertical().id_salt("seltree").auto_shrink([false, false]).show(ui, |ui| {
                            let checked = Some(&mut self.candidates.checked);
                            if let Some(n) = pe::part_tree_checked(ui, "sel", &shown, &self.sel_filter, &categories(), &mut self.sel_part, false, checked, &pe::PartMarks::new()) {
                                chosen = Some(n);
                            }
                        });
                    });
                    ui.separator();
                    if self.candidates.shown {
                        ui.vertical(|ui| self.candidates.show(ui, db, prj, &mut self.sel_part));
                        return;
                    }
                    egui::ScrollArea::vertical().id_salt("selpart").show(ui, |ui| {
                        match self.sel_part.as_ref().and_then(|n| all.iter().copied().find(|p| &p.number == n)) {
                            Some(p) => {
                                if let Some(w) = &wish {
                                    match w.wanted.fits(p) {
                                        Ok(0) => {}
                                        Ok(open) => _ = ui.weak(tr_fmt!("{} open templates", open)),
                                        Err(why) => _ = ui.colored_label(crate::style::warning(), why),
                                    }
                                } else if replace.is_none() && terminals.is_none() {
                                    offered_accessories(ui, prj, db, &tag, p, &mut self.sel_accessories.1);
                                }
                                // Of the project where the database has none of the number.
                                if db.get(&p.number).is_none() {
                                    pe::part_summary(ui, p);
                                } else {
                                    links::without_project(ctx, || pe::part_summary(ui, p));
                                }
                            }
                            None => {
                                ui.weak(match (&terminals, &replace) {
                                    _ if wish.is_some() => tr("Select a part. Double click assigns it to the area.").to_string(),
                                    (Some(t), _) => tr_fmt!("Select a part. Double click gives it to {}.", t.name),
                                    (None, Some(old)) => tr_fmt!("Select a part. Double click puts it in place of {}.", old),
                                    (None, None) => tr("Select a part. Double click adds it to the device.").to_string(),
                                });
                            }
                        }
                    });
                });
            });
        });
        if !open || chosen.is_some() {
            self.select = None;
        } else if let Some(req) = &mut self.select {
            req.replace.clone_from(&replace);
        }
        // A double click takes the part marked before it with its accessories, another part alone.
        let accessories = if chosen == self.sel_accessories.0 && replace.is_none() && terminals.is_none() { std::mem::take(&mut self.sel_accessories.1).into_iter().collect() } else { Vec::new() };
        chosen.map(|number| Choice { tag, place, terminals, number, replace, accessories, area: area.map(|id| (id, self.sel_designations)) })
    }
}

#[cfg(test)]
mod tests;
