//! Report tables as queries (roadmap 2.4, `docs/architecture/queries.md`): one
//! `report(name)` query per report, kept from analysis to analysis in [`ReportDb`].
//! A report that declares what it reads ([`Report::reads`] and [`Report::areas`], through a
//! [`Reader`]) is computed again only when one of those areas or the language changed;
//! the others (the old `fn(&Project, &Analysis)`) are wrapped: they read everything, so
//! they are computed again with every analysis, as before. The checks declare their reads
//! the same way ([`crate::ext::Reads::Declared`], through the same [`Reader`]).

use crate::analysis::Analysis;
use crate::ext::{Report, Slice};
use crate::index::{DeviceEntry, Index, Loc};
use crate::model::forms::Forms;
use crate::model::macros::Macro;
use crate::model::project_template::TemplateDefinition;
use crate::model::standards::Standards;
use crate::model::graphics::{DefaultLayers, Layer};
use crate::model::revision::Revision;
use crate::model::revision_style::RevisionMarking;
use crate::model::{Layout, Project, ProjectInfo, ReportId, Section};
use crate::netlist::{Connection, Netlist};
use crate::parts::Part;
use crate::production::Ends;
use crate::table::Table;
use openecraft_query::{Db, Durability, Error, Query};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

pub mod sent;

/// A part of the project or of its analysis a report or a check can declare to read ([`Report::areas`],
/// [`crate::ext::Declared::areas`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Area {
    /// The panel layout (`Project::layout`), with the standards its macros resolve through (`Project::standards`).
    Layout,
    /// The parts of the project (`Project::parts`) with the language and the currency they are shown in
    /// (`Languages::source`, `settings::PART_CURRENCY`).
    Parts,
    /// The pages and the sections of the project, with the page types that say how their pages are analysed.
    Pages,
    /// The project without its pages and sections, without what only presents it (info, the forms but
    /// the plot frames and the default frame, General's and those of the standards, report blocks, revisions, review, baselines, workflow,
    /// templates, the macros kept, layers, subprojects, imported sources, check settings but the values a rescue copy lost) and without the counter of new
    /// ids: [`Reader::view`] gives these empty, but for the currency of the part prices, the rules of the path function texts and what the bill of materials has of a harness. The plot frames stay: they place the cross references.
    Rest,
    /// `Analysis::netlist`.
    Netlist,
    /// `Analysis::open`.
    Open,
    /// `Analysis::connections`.
    Connections,
    /// `Analysis::index`.
    Index,
    /// `Analysis::ends`: the wires ending at each connection point.
    Ends,
    /// The title blocks, plot frames and report forms (`Project::forms`) with the standards they resolve through, not part of [`Area::Rest`].
    Forms,
    /// The project template: its parameters and formulas (`Project::template`), not part of [`Area::Rest`].
    Template,
    /// The project information (`Project::info`), not part of [`Area::Rest`]: a property can show it through its format.
    Info,
    /// What a page is printed with besides its content, not part of [`Area::Rest`]: the layers
    /// (`Project::layers`, `Project::default_layers`), the revisions (`Project::revisions`) and how changes since one
    /// are marked (`Project::revision_marking`).
    Printing,
    /// `Analysis::routing`: the wires, cables and tubes routed in 3D and their bundles.
    Routing,
    /// `Analysis::field`: the field cables planned through the route network.
    Field,
    /// `Analysis::wiring`: the virtual wiring of the panel layout.
    Wiring,
    /// `Analysis::open_wires`: the connections the virtual wiring could not route.
    OpenWires,
    /// `Analysis::duct_fill`: the fill levels of the cable ducts.
    DuctFill,
    /// What importers kept of their files (`Project::import_sources`), not part of [`Area::Rest`].
    Sources,
    /// `Analysis::issues`: what the checks found, for a report. The host sets it after the analysis was built, so it
    /// is compared each time a report that declares it is asked for.
    Issues,
    /// `Analysis::connections` with the names of their ends, as external plugins get them ([`sent`]).
    SentConnections,
    /// The nets of `Analysis::netlist` with the names of their points, as external plugins get them ([`sent`]).
    SentNets,
    /// [`Area::Pages`] for a report that shows where a symbol is drawn only as its page reference (page, column, row):
    /// symbols moved without a change of what they are connected to and where they are shown leave it as it is
    /// ([`crate::netlist::pages_read_alike`]). A report that reads the nets or the connections declares them too.
    /// Row targets by page and symbol id stay right; a report that gives a position in millimetres declares `Pages`.
    PagesRead,
    /// [`Area::Index`] for such a report: which functions a device has, in their order, without where they are drawn.
    IndexRead,
    /// The macros with parameters the project keeps (`Project::component_classes`), not part of [`Area::Rest`].
    Macros,
}

/// The pages, the sections and the page types, one input.
type Pages = (crate::model::PageList, Vec<Section>, Vec<crate::model::page_types::PageType>);

/// The project of [`Area::Rest`].
fn rest(prj: &Project) -> Project {
    let mut r = prj.without_pages();
    r.sections.clear();
    r.page_types.clear();
    r.scripts.clear();
    r.numbering_schemes.clear();
    r.comparison_schemes.clear();
    r.member_numberings.clear();
    r.designation_schemes.clear();
    r.parts_import_schemes.clear();
    r.collected_files.clear();
    r.scheme_bundles = Default::default();
    r.component_classes.clear();
    r.macro_update_schemes.clear();
    r.info = Default::default();
    keep_currency(&mut r, prj);
    keep_path_text_rules(&mut r, prj);
    keep_harness_material(&mut r, prj);
    // The frames give the columns of a cross reference (`frame::reference`).
    r.forms = crate::model::forms::Forms { frames: std::mem::take(&mut r.forms.frames), default_frame: std::mem::take(&mut r.forms.default_frame), ..Default::default() };
    // The standards hold items of the kinds left out here too.
    r.standards.forget(&["title_block", "report_form", "report_scheme", "report_definition", "numbering_scheme", "comparison_scheme", "workflow_bundle", "check_scheme", "revision_style", "revision_index_scheme", "component_class", "macro_update_scheme", "member_numbering", "designation_scheme", "parts_import_scheme"]);
    r.report_blocks.clear();
    r.revisions.clear();
    r.review = Default::default();
    r.workflow = Default::default();
    r.template = Default::default();
    r.page_templates.clear();
    r.layers.clear();
    r.default_layers = Default::default();
    r.plot_table = None;
    r.subprojects = Default::default();
    r.import_sources.clear();
    // The values a rescue copy lost stay: a check tells of them.
    r.check_settings = crate::model::checks::CheckSettings { unknown_values: std::mem::take(&mut r.check_settings.unknown_values), ..Default::default() };
    r.revision_marking = Default::default();
    r.next_id = 0;
    r
}

/// Gives `view` the currency `prj` shows its prices in: a view without it would show each part's own.
fn keep_currency(view: &mut Project, prj: &Project) {
    let currency = crate::parts::currency(prj);
    if !currency.is_empty() {
        view.info.properties.insert(crate::settings::PART_CURRENCY.into(), currency);
    }
}

/// Gives `view` which path function text the functions of `prj` take ([`crate::text::path_text_of`]): a view without it
/// would show the first of the column.
fn keep_path_text_rules(view: &mut Project, prj: &Project) {
    use crate::settings::{PATH_TEXT, PATH_TEXT_CONTACTS, PATH_TEXT_PLC, PATH_TEXT_PLUGS, PATH_TEXT_TERMINALS};
    for key in [PATH_TEXT, PATH_TEXT_CONTACTS, PATH_TEXT_TERMINALS, PATH_TEXT_PLUGS, PATH_TEXT_PLC] {
        if let Some(rule) = prj.info.properties.get(key) {
            view.info.properties.insert(key.into(), rule.clone());
        }
    }
}

/// Gives `view` what the bill of materials of `prj` has of a harness ([`crate::settings::harness_material`]).
fn keep_harness_material(view: &mut Project, prj: &Project) {
    if let Some(choice) = prj.info.properties.get(crate::settings::HARNESS_MATERIAL) {
        view.info.properties.insert(crate::settings::HARNESS_MATERIAL.into(), choice.clone());
    }
}

/// What a report that declares its reads gets: the project and its analysis, with the reads recorded.
pub struct Reader<'a> {
    prj: &'a Project,
    an: &'a Analysis,
    db: Option<&'a Db>,
    /// The areas the report declared.
    areas: &'a [Area],
    /// A read of an area not in `areas` is noted also without `db`.
    apart: bool,
    /// The part of the project a check of [`crate::ext::Check::declared`] reads, compared by value.
    slice: Option<&'a Slice>,
}

thread_local! {
    /// The areas the report or check being computed read although it did not declare them: a bug
    /// that [`ReportDb::undeclared`] and [`crate::ext::CheckQueries::undeclared`] show to the tests
    /// (the table or the issues of the run are still made).
    static UNDECLARED: Cell<Vec<Area>> = const { Cell::new(Vec::new()) };
}

impl<'a> Reader<'a> {
    /// A reader that records nothing, for a check or a report run apart from the queries
    /// ([`crate::ext::Check::reading`], `report_def::run`).
    pub fn plain(prj: &'a Project, an: &'a Analysis) -> Reader<'a> {
        Reader { prj, an, db: None, areas: &[], apart: false, slice: None }
    }

    /// A reader that records the reads in `db` (a query of a report or a check).
    pub(crate) fn recording(prj: &'a Project, an: &'a Analysis, db: &'a Db, areas: &'a [Area], slice: Option<&'a Slice>) -> Reader<'a> {
        Reader { prj, an, db: Some(db), areas, apart: false, slice }
    }

    /// A reader for a report computed outside the queries ([`ReportDb::table_apart`]).
    fn apart(prj: &'a Project, an: &'a Analysis, areas: &'a [Area]) -> Reader<'a> {
        Reader { prj, an, db: None, areas, apart: true, slice: None }
    }

    /// Has the table or the issues depend on every analysis, whatever else they read.
    pub(crate) fn each_analysis(&self) {
        if let Some(db) = self.db {
            db.input::<_, u64>("analysis", &()).ok();
        }
    }

    fn read(&self, area: Area) {
        if self.db.is_none() && !self.apart {
            return;
        }
        if !self.areas.contains(&area) {
            // Not declared: whatever the state of the inputs, the table depends on every analysis,
            // so it is never stale; the tests see the bug through `ReportDb::undeclared`.
            self.each_analysis();
            let mut v = UNDECLARED.take();
            v.push(area);
            UNDECLARED.set(v);
            return;
        }
        // Only the read is recorded; the value is in the project or the analysis.
        if let Some(db) = self.db {
            db.input::<_, u64>("area", &(area as u64)).ok();
        }
    }

    /// The project, for a report that reads only `areas` of it (and the language):
    /// it is computed again only when one of them changes. Reading more is a bug the
    /// tests of the report catch (an edit of another area must not change its table).
    /// [`Reader::view`] is the safe form.
    pub fn project(&self, areas: &[Area]) -> &'a Project {
        areas.iter().for_each(|a| self.read(*a));
        self.prj
    }

    /// A project that has only the project `areas` ([`Area::Layout`], [`Area::Parts`], [`Area::Pages`] or [`Area::PagesRead`],
    /// [`Area::Rest`], [`Area::Forms`], [`Area::Template`], [`Area::Info`], [`Area::Macros`] and [`Area::Printing`]): a report or check cannot read more than it
    /// declared, the rest is empty. [`Area::Rest`] has of the forms only the plot frames and the default frame:
    /// one that reads the title blocks, the report forms or the parameters of the template declares
    /// [`Area::Forms`] or [`Area::Template`], one that reads the project information [`Area::Info`], one that
    /// prints the pages with their layers and revisions [`Area::Printing`]. The areas of
    /// the analysis are read by [`Reader::netlist`], [`Reader::open`], [`Reader::connections`], [`Reader::index`],
    /// [`Reader::ends`], [`Reader::routing`], [`Reader::field`], [`Reader::wiring`], [`Reader::open_wires`],
    /// [`Reader::duct_fill`] and [`Reader::issues`].
    pub fn view(&self, areas: &[Area]) -> Project {
        areas.iter().for_each(|a| self.read(*a));
        let mut view = if areas.contains(&Area::Rest) { rest(self.prj) } else { Project::default() };
        for a in areas {
            match a {
                Area::Layout => (view.layout, view.standards) = (self.prj.layout.clone(), self.prj.standards.clone()),
                Area::Parts => {
                    view.parts = self.prj.parts.clone();
                    view.languages.source.clone_from(&self.prj.languages.source);
                    keep_currency(&mut view, self.prj);
                }
                Area::Pages | Area::PagesRead => (view.pages, view.sections, view.page_types) = (self.prj.pages.clone(), self.prj.sections.clone(), self.prj.page_types.clone()),
                Area::Forms => (view.forms, view.standards) = (self.prj.forms.clone(), self.prj.standards.clone()),
                Area::Template => view.template = self.prj.template.clone(),
                Area::Info => view.info = self.prj.info.clone(),
                Area::Macros => view.component_classes = self.prj.component_classes.clone(),
                Area::Sources => view.import_sources = self.prj.import_sources.clone(),
                Area::Printing => {
                    (view.layers, view.default_layers, view.revisions) = (self.prj.layers.clone(), self.prj.default_layers.clone(), self.prj.revisions.clone());
                    view.revision_marking = self.prj.revision_marking.clone();
                    // The revision style and the numbering of the index may come from a standard.
                    view.standards = self.prj.standards.clone();
                }
                Area::Rest | Area::Netlist | Area::Open | Area::Connections | Area::Index | Area::Ends | Area::Routing | Area::Field | Area::Wiring | Area::OpenWires | Area::DuctFill | Area::Issues | Area::SentConnections | Area::SentNets | Area::IndexRead => {}
            }
        }
        view
    }

    /// The project of [`Area::Rest`], the same `Arc` from analysis to analysis while it stays equal, so that a report which
    /// keeps parts of its table ([`Reader::keep`]) sees by the pointer that nothing beside the pages changed.
    pub fn rest(&self) -> Arc<Project> {
        self.read(Area::Rest);
        let held = if self.keeps() { self.an.report_parts().rest.lock().ok().and_then(|r| r.clone()) } else { None };
        held.filter(|(of, _)| *of == self.an.id).map_or_else(|| Arc::new(rest(self.prj)), |(_, rest)| rest)
    }

    /// The netlist, the netlist with the terminal sides apart and the connections as the analysis shares them: the same
    /// `Arc` each while they stay equal.
    pub fn shared_nets(&self) -> (Arc<Netlist>, Arc<Netlist>, Arc<Vec<Connection>>) {
        [Area::Netlist, Area::Open, Area::Connections].into_iter().for_each(|a| self.read(a));
        (self.an.netlist.clone(), self.an.open.clone(), self.an.connections.clone())
    }

    /// It is asked by the report queries, whose tables follow each other: only then parts are kept.
    fn keeps(&self) -> bool {
        self.an.id != 0 && (self.db.is_some() || self.apart)
    }

    /// What the last run of a report kept under `name` ([`Reader::keep`]) in the language of now, taken out: a run beside this
    /// one, or one after a run that did not come to its end, finds nothing and makes its table in full. The value may be of any
    /// earlier state of the project, so it has to hold what it was made from: the report compares that itself.
    pub fn take_kept<T: Any + Send>(&self, name: &str) -> Option<T> {
        if !self.keeps() {
            return None;
        }
        let (lang, value) = self.an.report_parts().values.lock().ok()?.remove(name)?;
        (lang == openecraft_i18n::lang()).then(|| value.downcast().ok().map(|v| *v)).flatten()
    }

    /// Keeps `value` under `name` for the next run of the report ([`Reader::take_kept`]), whichever analysis asks for it.
    pub fn keep<T: Any + Send>(&self, name: &str, value: T) {
        if !self.keeps() {
            return;
        }
        // Dropped after the lock, as it may be large.
        let _before = self.an.report_parts().values.lock().ok().and_then(|mut v| v.insert(name.to_string(), (openecraft_i18n::lang(), Box::new(value))));
    }

    /// The analysis, for its kept results; the caller names the areas they read ([`Reader::project`]).
    pub(crate) fn analysis(&self) -> &'a Analysis {
        self.an
    }

    /// The netlist of the analysis.
    pub fn netlist(&self) -> &'a Netlist {
        self.read(Area::Netlist);
        &self.an.netlist
    }

    /// The netlist with the terminal sides apart.
    pub fn open(&self) -> &'a Netlist {
        self.read(Area::Open);
        &self.an.open
    }

    /// The point-to-point connections of the analysis.
    pub fn connections(&self) -> &'a [Connection] {
        self.read(Area::Connections);
        &self.an.connections
    }

    /// [`Area::PagesRead`] when the report declares that, else [`Area::Pages`].
    pub(crate) fn pages_area(&self) -> Area {
        if self.areas.contains(&Area::PagesRead) { Area::PagesRead } else { Area::Pages }
    }

    /// The device index of the analysis, as [`Area::IndexRead`] when the report declares that.
    pub fn index(&self) -> &'a Index {
        self.read(if self.areas.contains(&Area::IndexRead) { Area::IndexRead } else { Area::Index });
        &self.an.index
    }

    /// The wires ending at each connection point.
    pub fn ends(&self) -> &'a Ends {
        self.read(Area::Ends);
        &self.an.ends
    }

    /// The 3D routing of the analysis.
    pub fn routing(&self) -> &'a crate::routing3d::Routing {
        self.read(Area::Routing);
        &self.an.routing
    }

    /// The field plan of the analysis.
    pub fn field(&self) -> &'a crate::field::Plan {
        self.read(Area::Field);
        &self.an.field
    }

    /// The virtual wiring of the panel layout.
    pub fn wiring(&self) -> &'a [crate::panel::RoutedWire] {
        self.read(Area::Wiring);
        &self.an.wiring
    }

    /// The connections the virtual wiring could not route.
    pub fn open_wires(&self) -> &'a [crate::panel::OpenWire] {
        self.read(Area::OpenWires);
        &self.an.open_wires
    }

    /// The fill levels of the cable ducts.
    pub fn duct_fill(&self) -> &'a [crate::panel::DuctFill] {
        self.read(Area::DuctFill);
        &self.an.duct_fill
    }

    /// The issues the checks of the host found.
    pub fn issues(&self) -> &'a [crate::issue::Issue] {
        self.read(Area::Issues);
        &self.an.issues
    }

    /// The connections as an external plugin gets them.
    pub fn sent_connections(&self) -> &'a [sent::Connection] {
        self.read(Area::SentConnections);
        self.an.sent.connections(self.prj, self.an)
    }

    /// The nets as an external plugin gets them.
    pub fn sent_nets(&self) -> &'a [sent::Net] {
        self.read(Area::SentNets);
        self.an.sent.nets(self.prj, self.an)
    }

    /// The part of the project a check made with [`crate::ext::Check::declared`] reads.
    pub(crate) fn slice<V: 'static>(&self) -> &'a V {
        self.slice.expect("a slice is read by a check of Check::declared").get()
    }
}

/// The areas the report or check being computed read without declaring them, taken.
pub(crate) fn take_undeclared() -> Vec<Area> {
    UNDECLARED.take()
}

type Context = (*const Project, *const Analysis);

thread_local! {
    /// The project and analysis of the report being computed (a query is a plain
    /// function of the database, so they are handed over here).
    static CONTEXT: Cell<Option<Context>> = const { Cell::new(None) };
    /// What the report query is to do instead of computing the table ([`ReportDb::table_apart`]).
    static APART: RefCell<Apart> = const { RefCell::new(Apart::No) };
}

/// A report that declares its reads, computed outside the queries.
#[derive(Default)]
enum Apart {
    /// The query computes the table.
    #[default]
    No,
    /// Only a table the queries hold is asked for: the query ends with an error, which keeps what they hold.
    Probe,
    /// The table was computed; with `true` it read an area it did not declare, so it depends on every analysis.
    Ready(Arc<Table>, bool),
}

/// The table in an `Arc` of its own: one made outside the queries is handed over without a copy of its rows.
static REPORT: Query<String, Arc<Table>> = Query { name: "report", run: report };

fn report(db: &Db, name: String) -> Result<Arc<Table>, Error> {
    db.input::<_, String>("language", &())?;
    let (prj, an) = CONTEXT.with(Cell::get).expect("a report query runs inside ReportDb::table");
    // SAFETY: `ReportDb::table` sets the context from references that outlive the call and clears it before returning.
    let (prj, an) = unsafe { (&*prj, &*an) };
    let Some(r) = an.reports().iter().find(|r| r.name == name) else { return Ok(Arc::default()) };
    let apart = APART.take();
    if matches!(apart, Apart::Probe) {
        return Err(Error::Cancelled);
    }
    db.input::<_, (usize, usize, u64)>("report_fn", &name)?;
    let table = match &r.reads {
        Some(reads) => {
            if r.areas.is_empty() {
                // Declares reads but no areas: nothing is synced for it, so every analysis is a change.
                db.input::<_, u64>("analysis", &())?;
            }
            if r.stamp.is_some() {
                db.input::<_, u64>("report_stamp", &name)?;
            }
            let rd = Reader::recording(prj, an, db, &r.areas, None);
            match apart {
                Apart::Ready(table, every) => {
                    rd.project(&r.areas);
                    if every {
                        rd.each_analysis();
                    }
                    Ok(table)
                }
                Apart::No | Apart::Probe => reads(&rd).map(Arc::new),
            }
        }
        None => {
            // Wrapped: reads everything, so every analysis is a change.
            db.input::<_, u64>("analysis", &())?;
            (r.run)(prj, an).map(Arc::new)
        }
    };
    // A failure may pass (a plugin that did not answer in time): the next analysis asks again.
    if !matches!(&table, Ok(t) if !t.failed) {
        db.input::<_, u64>("analysis", &())?;
    }
    Ok(table.unwrap_or_default())
}

/// The copies of what the declared reports or checks read, as they were last compared.
#[derive(Clone, Default)]
struct Copies {
    // The macros of the layout, the plot frames and the title blocks of the forms resolve through the standards
    // (`Project::resolve_with`): they are compared with them.
    layout: Option<Arc<(Layout, Standards)>>,
    parts: Option<Arc<(Vec<Part>, String, String)>>,
    pages: Option<Arc<Pages>>,
    rest: Option<Arc<Project>>,
    netlist: Option<Arc<Netlist>>,
    open: Option<Arc<Netlist>>,
    connections: Option<Arc<Vec<Connection>>>,
    index: Option<Arc<Index>>,
    ends: Option<Arc<Ends>>,
    forms: Option<Arc<(Forms, Standards)>>,
    template: Option<Arc<TemplateDefinition>>,
    info: Option<Arc<ProjectInfo>>,
    macros: Option<Arc<Vec<crate::parts::Shared<Macro>>>>,
    sources: Option<Arc<Sources>>,
    printing: Option<Arc<Printing>>,
    routing: Option<Arc<crate::routing3d::Routing>>,
    field: Option<Arc<crate::field::Plan>>,
    wiring: Option<Arc<Vec<crate::panel::RoutedWire>>>,
    open_wires: Option<Arc<Vec<crate::panel::OpenWire>>>,
    duct_fill: Option<Arc<Vec<crate::panel::DuctFill>>>,
    issues: Option<Arc<Vec<crate::issue::Issue>>>,
    sent_connections: Option<Arc<Vec<sent::Connection>>>,
    sent_nets: Option<Arc<Vec<sent::Net>>>,
    pages_read: Option<Arc<Pages>>,
    index_read: Option<Arc<Index>>,
}

/// What [`Area::Sources`] holds.
type Sources = BTreeMap<String, crate::parts::Shared<serde_json::Value>>;

/// What [`Area::Printing`] holds: the layers, the default layers, the revisions and their marking.
type Printing = (Vec<Layer>, DefaultLayers, Vec<Revision>, RevisionMarking, Standards);

/// Takes a new copy when `same` says the held one is not what the project has now; true when it did.
fn keep<V>(held: &mut Option<Arc<V>>, same: impl FnOnce(&V) -> bool, now: impl FnOnce() -> V) -> bool {
    if held.as_deref().is_some_and(same) {
        return false;
    }
    *held = Some(Arc::new(now()));
    true
}

/// Like [`keep`] for an area the analysis holds in an `Arc` it keeps while the area stays equal: the same `Arc` is
/// the same area, without a comparison; an equal one is taken without a copy, so the next comparison is by pointer.
fn keep_shared<V: PartialEq>(held: &mut Option<Arc<V>>, now: &Arc<V>) -> bool {
    let changed = match held {
        Some(h) if Arc::ptr_eq(h, now) => return false,
        Some(h) => **h != **now,
        None => true,
    };
    *held = Some(now.clone());
    changed
}

/// The pages of `prj` for [`Area::PagesRead`]: true when they are not read like the held ones. The new ones are held either
/// way, so the next comparison finds the pages by pointer.
fn keep_read(held: &mut Option<Arc<Pages>>, prj: &Project, an: &Analysis) -> bool {
    let alike = held.as_deref().is_some_and(|(pages, sections, types)| {
        *sections == prj.sections && *types == prj.page_types && if formatted(prj) { *pages == prj.pages } else { crate::netlist::pages_read_alike(prj, &an.open, pages) }
    });
    *held = Some(Arc::new((prj.pages.clone(), prj.sections.clone(), prj.page_types.clone())));
    !alike
}

/// The project has a property of devices with a format, which can show anything of a page (a column of the device list).
fn formatted(prj: &Project) -> bool {
    crate::schema::Schema::of(prj).all(crate::properties::ObjectClass::Device).any(|d| !d.builtin && !d.format.text.trim().is_empty())
}

/// The same devices and interruption points with the same functions in the same order, wherever they are drawn.
fn index_reads_alike(a: &Index, b: &Index) -> bool {
    let same = |a: &[Loc], b: &[Loc]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a.page, a.sym_id) == (b.page, b.sym_id));
    let device = |a: &DeviceEntry, b: &DeviceEntry| {
        let DeviceEntry { mains, auxs, others, plc_points, overviews, boxes } = a;
        same(mains, &b.mains) && same(auxs, &b.auxs) && same(others, &b.others) && same(plc_points, &b.plc_points) && same(overviews, &b.overviews) && same(boxes, &b.boxes)
    };
    a.devices.len() == b.devices.len()
        && a.devices.iter().zip(b.devices.iter()).all(|((x, a), (y, b))| x == y && device(a, b))
        && a.interruptions.len() == b.interruptions.len()
        && a.interruptions.iter().zip(b.interruptions.iter()).all(|((x, a), (y, b))| x == y && same(a, b))
        && a.star_sources.len() == b.star_sources.len()
        && a.star_sources.iter().zip(b.star_sources.iter()).all(|((x, a), (y, b))| x == y && same(a, b))
        && a.by_hand.len() == b.by_hand.len()
        && a.by_hand.iter().zip(b.by_hand.iter()).all(|((x, a), (y, b))| x == y && a.len() == b.len() && a.iter().zip(b).all(|((a, k), (b, l))| k == l && (a.page, a.sym_id) == (b.page, b.sym_id)))
}

/// The project of [`Area::Rest`] as it was compared last, with the `id` of the analysis it was compared for.
type HeldRest = Arc<Mutex<Option<(u64, Arc<Project>)>>>;

/// What the reports keep for their next tables beside the queries ([`Reader::keep`], [`Reader::rest`]), shared by all handles
/// to the same queries.
#[derive(Clone, Default)]
pub(crate) struct Parts {
    /// By name, with the language they were made in.
    values: Arc<Mutex<HashMap<String, KeptValue>>>,
    rest: HeldRest,
}

type KeptValue = (openecraft_i18n::Lang, Box<dyn Any + Send>);

/// The areas of a project and its analysis as inputs of a query database: each area is the input
/// `area(n)`, a number raised whenever the area differs from the copy compared last.
#[derive(Clone, Default)]
pub(crate) struct Areas {
    /// The copy of [`Area::Rest`] for [`Reader::rest`].
    held_rest: HeldRest,
    copies: Copies,
    numbers: BTreeMap<Area, u64>,
    /// The analysis each copy was last compared for.
    compared: BTreeMap<Area, u64>,
}

impl Areas {
    /// Compares the copies of `areas` with `prj` and `an`, raising the number of each that changed. Each
    /// area is compared once for each analysis (always for an analysis that was not built, and always the issues,
    /// which the host sets later): the tables and
    /// issues of an analysis stay those of the project it was built from, also while report pages are
    /// generated into the project (`report_blocks::follow`).
    pub(crate) fn sync(&mut self, prj: &Project, an: &Analysis, areas: &[Area]) {
        if areas.contains(&Area::PagesRead) {
            // The pages are judged with the nets and the rest of this project. A change of those that goes back before a
            // report asks for them must not be missed: they are compared whenever the pages are.
            self.sync(prj, an, &[Area::Rest, Area::Open]);
        }
        let c = &mut self.copies;
        for area in areas {
            if an.id != 0 && *area != Area::Issues && self.compared.insert(*area, an.id) == Some(an.id) {
                continue;
            }
            let new = match area {
                Area::Layout => keep(&mut c.layout, |(l, s)| *l == prj.layout && *s == prj.standards, || (prj.layout.clone(), prj.standards.clone())),
                Area::Parts => {
                    let currency = crate::parts::currency(prj);
                    keep(&mut c.parts, |(p, l, c)| *p == prj.parts && *l == prj.languages.source && *c == currency, || (prj.parts.clone(), prj.languages.source.clone(), currency.clone()))
                }
                Area::Pages => keep(&mut c.pages, |(p, s, t)| *p == prj.pages && *s == prj.sections && *t == prj.page_types, || (prj.pages.clone(), prj.sections.clone(), prj.page_types.clone())),
                Area::Rest => {
                    let now = rest(prj);
                    let same = c.rest.as_deref() == Some(&now);
                    keep(&mut c.rest, |_| same, || now)
                }
                Area::Forms => keep(&mut c.forms, |(f, s)| *f == prj.forms && *s == prj.standards, || (prj.forms.clone(), prj.standards.clone())),
                Area::Template => keep(&mut c.template, |t| *t == prj.template, || prj.template.clone()),
                Area::Netlist => keep_shared(&mut c.netlist, &an.netlist),
                Area::Open => keep_shared(&mut c.open, &an.open),
                Area::Connections => keep_shared(&mut c.connections, &an.connections),
                Area::Index => keep(&mut c.index, |v| *v == an.index, || an.index.clone()),
                Area::Ends => keep_shared(&mut c.ends, &an.ends),
                Area::Info => keep(&mut c.info, |i| *i == prj.info, || prj.info.clone()),
                Area::Macros => keep(&mut c.macros, |v| *v == prj.component_classes, || prj.component_classes.clone()),
                Area::Sources => keep(&mut c.sources, |v| *v == prj.import_sources, || prj.import_sources.clone()),
                Area::Printing => keep(
                    &mut c.printing,
                    |(l, d, r, m, s)| *l == prj.layers && *d == prj.default_layers && *r == prj.revisions && *m == prj.revision_marking && *s == prj.standards,
                    || (prj.layers.clone(), prj.default_layers.clone(), prj.revisions.clone(), prj.revision_marking.clone(), prj.standards.clone()),
                ),
                Area::Routing => keep(&mut c.routing, |v| *v == an.routing, || an.routing.clone()),
                Area::Field => keep(&mut c.field, |v| *v == an.field, || an.field.clone()),
                Area::Wiring => keep(&mut c.wiring, |v| *v == an.wiring, || an.wiring.clone()),
                Area::OpenWires => keep_shared(&mut c.open_wires, &an.open_wires),
                Area::DuctFill => keep(&mut c.duct_fill, |v| *v == an.duct_fill, || an.duct_fill.clone()),
                Area::Issues => keep(&mut c.issues, |v| *v == an.issues, || an.issues.clone()),
                Area::SentConnections => keep_shared(&mut c.sent_connections, an.sent.connections(prj, an)),
                Area::SentNets => keep_shared(&mut c.sent_nets, an.sent.nets(prj, an)),
                Area::PagesRead => keep_read(&mut c.pages_read, prj, an),
                Area::IndexRead => {
                    let changed = c.index_read.as_deref().is_none_or(|held| !index_reads_alike(held, &an.index));
                    if changed {
                        c.index_read = Some(Arc::new(an.index.clone()));
                    }
                    changed
                }
            };
            if new {
                *self.numbers.entry(*area).or_default() += 1;
            }
        }
        if let (true, Some(rest), Ok(mut held)) = (areas.contains(&Area::Rest), &c.rest, self.held_rest.lock()) {
            *held = Some((an.id, rest.clone()));
        }
    }

    /// Whether `areas` may be those compared last, told without comparing or copying anything: `false` when an area the
    /// analysis shares while it stays the same is another one now, and for those made only to be sent, which cost their making.
    fn may_be_same(&self, an: &Analysis, areas: &[Area]) -> bool {
        fn same<V>(held: &Option<Arc<V>>, now: &Arc<V>) -> bool {
            held.as_ref().is_some_and(|held| Arc::ptr_eq(held, now))
        }
        let c = &self.copies;
        areas.iter().all(|area| match area {
            Area::Netlist => same(&c.netlist, &an.netlist),
            Area::Open => same(&c.open, &an.open),
            Area::Connections => same(&c.connections, &an.connections),
            Area::Ends => same(&c.ends, &an.ends),
            Area::SentConnections | Area::SentNets => false,
            _ => self.numbers.contains_key(area),
        })
    }

    /// Sets the inputs of `areas` in `db` to their numbers.
    pub(crate) fn set(&self, db: &mut Db, areas: &[Area]) {
        for area in areas {
            db.set_input("area", &(*area as u64), self.numbers.get(area).copied().unwrap_or_default(), Durability::Low);
        }
    }
}

/// What was read without being declared: each name with each area once, however often it was read.
#[derive(Clone, Debug)]
pub struct Undeclared<A: Ord>(BTreeSet<(String, A)>);

impl<A: Ord> Default for Undeclared<A> {
    fn default() -> Self {
        Self(BTreeSet::new())
    }
}

impl<A: Ord + Clone> Undeclared<A> {
    /// Notes that `name` read `area`.
    pub fn record(&mut self, name: &str, area: A) {
        self.0.insert((name.to_string(), area));
    }

    /// The names and areas, sorted.
    pub fn list(&self) -> Vec<(String, A)> {
        self.0.iter().cloned().collect()
    }
}

#[derive(Default)]
struct Inner {
    db: Db,
    /// The analysis the inputs were last set for.
    synced: u64,
    areas: Areas,
    /// Areas declared reports read without declaring them, for tests.
    undeclared: Undeclared<Area>,
    /// How often the queries were asked for a table they did not hold ([`Apart::Probe`]).
    probed: usize,
}

/// The report queries of a project, shared by the analyses built one after the other
/// with the same [`crate::analysis::QueryDb`]. A clone is a handle to the same queries: a table one
/// analysis computed is kept for the analyses built on a copy of its `QueryDb` (beside the window).
pub struct ReportDb(Arc<Mutex<Inner>>, Arc<Mutex<HashMap<ReportId, Arc<Table>>>>, Parts);

impl Default for ReportDb {
    fn default() -> Self {
        let parts = Parts::default();
        let areas = Areas { held_rest: parts.rest.clone(), ..Default::default() };
        ReportDb(Arc::new(Mutex::new(Inner { areas, ..Default::default() })), Arc::default(), parts)
    }
}

impl Clone for ReportDb {
    fn clone(&self) -> Self {
        self.share()
    }
}

fn address<T: ?Sized>(f: &Arc<T>) -> usize {
    Arc::as_ptr(f) as *const () as usize
}

/// The function of a report as the input `report_fn`: its key, or the addresses of its functions
/// (never 0, so a keyed report never equals an addressed one).
fn function(r: &Report) -> (usize, usize, u64) {
    match r.key {
        Some(k) => (0, 0, k),
        None => (address(&r.run), r.reads.as_ref().map_or(0, address), 0),
    }
}

impl ReportDb {
    /// A handle to the same queries.
    pub fn share(&self) -> ReportDb {
        ReportDb(self.0.clone(), self.1.clone(), self.2.clone())
    }

    pub(crate) fn parts(&self) -> &Parts {
        &self.2
    }

    /// The table report `id` had last, of whichever analysis ([`Analysis::behind`]).
    pub(crate) fn last(&self, id: ReportId) -> Option<Arc<Table>> {
        self.1.lock().ok()?.get(&id).cloned()
    }

    pub(crate) fn forget_last(&self) {
        if let Ok(mut last) = self.1.lock() {
            last.clear();
        }
        // Parts of the tables of another project are of no use.
        let _parts = self.2.values.lock().map(|mut v| std::mem::take(&mut *v));
    }

    pub(crate) fn keep_last(&self, id: ReportId, table: &Arc<Table>) {
        if let Ok(mut last) = self.1.lock() {
            last.insert(id, table.clone());
        }
    }

    /// Tells the queries which functions the reports of the registry run now (the plugin
    /// set is an input: a report with another function is computed again).
    pub fn register(&self, reports: &[Report]) {
        let Ok(mut s) = self.0.lock() else { return };
        for r in reports {
            s.db.set_input("report_fn", &r.name, function(r), Durability::High);
        }
    }

    /// The table of `r` for `prj` and its analysis `an`; `None` when the queries cannot
    /// serve it (an analysis that was not built, a report asked for by a report).
    pub fn table(&self, prj: &Project, an: &Analysis, r: &Report) -> Option<Arc<Table>> {
        if an.id == 0 {
            return None;
        }
        Self::ask(&mut *self.0.try_lock().ok()?, prj, an, r, Apart::No)
    }

    /// [`ReportDb::table`] for a report that declares its reads and may take its time (an external program): the
    /// table the queries hold, else one computed while they are free for others, which they hold then. With `true`
    /// the table read an area the report did not declare.
    pub(crate) fn table_apart(&self, prj: &Project, an: &Analysis, r: &Report) -> (Arc<Table>, bool) {
        let held = || Self::ask(&mut *self.0.lock().ok()?, prj, an, r, Apart::Probe);
        let Some(reads) = r.reads.as_ref().filter(|_| an.id != 0) else { return (Arc::new((r.run)(prj, an).unwrap_or_default()), false) };
        if let Some(table) = held() {
            return (table, false);
        }
        // What a report that failed on this thread before left behind is not of this one.
        UNDECLARED.take();
        let table = Arc::new(reads(&Reader::apart(prj, an, &r.areas)).unwrap_or_else(|_| Table { failed: true, ..Default::default() }));
        let undeclared = UNDECLARED.take();
        let every = !undeclared.is_empty();
        let ready = Apart::Ready(table.clone(), every);
        UNDECLARED.set(undeclared);
        (self.0.lock().ok().and_then(|mut s| Self::ask(&mut s, prj, an, r, ready)).unwrap_or(table), every)
    }

    /// The tables of `reports`, if the queries hold them all for `an`: see [`Analysis::kept_reports`].
    pub(crate) fn kept(&self, prj: &Project, an: &Analysis, reports: &[&Report]) -> Option<Vec<Arc<Table>>> {
        if an.id == 0 {
            return None;
        }
        let mut s = self.0.lock().ok()?;
        // One without declared reads is made for every analysis.
        if !reports.iter().all(|r| r.reads.is_some() && !r.areas.is_empty() && s.areas.may_be_same(an, &r.areas)) {
            return None;
        }
        reports.iter().map(|r| Self::ask(&mut s, prj, an, r, Apart::Probe)).collect()
    }

    /// Asks the queries of `s` for the table of `r`.
    fn ask(s: &mut Inner, prj: &Project, an: &Analysis, r: &Report, apart: Apart) -> Option<Arc<Table>> {
        let probe = matches!(apart, Apart::Probe);
        if s.synced != an.id {
            s.synced = an.id;
            s.db.set_input("analysis", &(), an.id, Durability::Low);
        }
        // The function of the report as it is now (a job of a registry before may have set another).
        s.db.set_input("report_fn", &r.name, function(r), Durability::High);
        s.areas.sync(prj, an, &r.areas);
        s.areas.set(&mut s.db, &r.areas);
        if let Some(stamp) = &r.stamp {
            s.db.set_input("report_stamp", &r.name, stamp(), Durability::Low);
        }
        s.db.set_input("language", &(), openecraft_i18n::lang().code().to_string(), Durability::High);
        CONTEXT.with(|c| c.set(Some((prj, an))));
        APART.set(apart);
        let table = s.db.get(&REPORT, r.name.clone());
        APART.take();
        CONTEXT.with(|c| c.set(None));
        s.probed += usize::from(probe && table.is_err());
        for a in UNDECLARED.take() {
            s.undeclared.record(&r.name, a);
        }
        table.ok().map(|t| Arc::clone(&*t))
    }

    /// Runs `f` while the queries serve nobody else.
    #[cfg(test)]
    pub(crate) fn while_busy<R>(&self, f: impl FnOnce() -> R) -> R {
        let _busy = self.0.lock();
        f()
    }

    /// How often a report was computed (not counting kept ones), for tests.
    pub fn recomputed(&self) -> usize {
        self.0.lock().map_or(0, |s| s.db.recomputed("report") - s.probed)
    }

    /// The reports that read an area they did not declare, with the area, each once (for tests: every
    /// entry is a bug of the report, the list must be empty).
    pub fn undeclared(&self) -> Vec<(String, Area)> {
        self.0.lock().map_or_else(|_| Vec::new(), |s| s.undeclared.list())
    }
}
