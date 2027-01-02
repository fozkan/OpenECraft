//! External plugins: programs in any language, one folder each with a `plugin.json`
//!
//! ```json
//! { "id": "my_plugin", "name": "My plugin", "version": "1.0", "description": "…",
//!   "api": 1, "run": ["python3", "main.py"] }
//! ```
//!
//! For every request the program is started in its folder, gets one JSON object on
//! stdin and answers with one JSON object on stdout (protocol: `docs/plugins.md`).
//! `{"error": "…"}` is an error, `{"error": "…", "code": "not_found"}` one of a kind
//! ([`crate::ErrorKind`]). Not available in the browser (no processes).
//! `"graphics": false` (of the manifest, or of an entry of `describe`): the project is sent without
//! the drawings of its pages, and a command's answer keeps those on disk (`answered_project`).

use crate::params::{Args, Param, Text};
use crate::trust::{may_change, Abilities, Archive, ArchiveFiles, Judge, Signature, Unchanged};
use crate::{Charset, Effect, Export, Exported, Imported, LetterScheme, PropertyAsk, PropertyChoice, Registry, Table};
use crate::{Info, Plugin, API_VERSION};
use openecraft_core::model::{graphics_apart, Project};
use openecraft_core::report_queries::{Area, Reader};
use openecraft_core::issue::{Fix, Issue, IssueText, Severity};
use openecraft_i18n::tr_fmt;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub mod gateway;
mod wasm;

pub const MANIFEST: &str = "plugin.json";

/// Longest a plugin program may take for one request; then it is stopped.
pub const TIMEOUT: Duration = Duration::from_secs(300);

/// Longest it may take for an event, which comes with every change and has no result to wait for.
const EVENT_TIMEOUT: Duration = Duration::from_secs(30);

/// Longest it may take to check a deletion, for which the user waits.
const REMOVAL_TIMEOUT: Duration = Duration::from_secs(2);

/// Longest a property editor may take: it runs beside the window, but the user waits for its answer.
const EDITOR_TIMEOUT: Duration = Duration::from_secs(30);

/// The requests of a property editor.
const EDITOR_METHODS: [&str; 3] = ["property_choices", "property_form", "property_value"];

/// The time a program gets for `request`, with `longest` for a command.
fn time_for(request: &Value, longest: Duration) -> Duration {
    if request["method"] == "before_removal" {
        return longest.min(REMOVAL_TIMEOUT);
    }
    if request["method"].as_str().is_some_and(|m| EDITOR_METHODS.contains(&m)) {
        return longest.min(EDITOR_TIMEOUT);
    }
    if request["method"] == "event" || request["method"] == "events" { longest.min(EVENT_TIMEOUT) } else { longest }
}

/// Sends a request to the plugin and returns its answer.
pub type Transport = Arc<dyn Fn(&Value) -> Result<Value, String> + Send + Sync>;

#[derive(Deserialize)]
pub(crate) struct Manifest {
    #[serde(flatten)]
    pub(crate) info: Info,
    /// Who made it, as the plugin says itself.
    #[serde(default)]
    pub(crate) author: String,
    /// The lowest API version the plugin runs with.
    #[serde(default = "first_api")]
    api: u32,
    /// The highest one; without it every later version.
    #[serde(default)]
    api_max: Option<u32>,
    #[serde(default)]
    pub(crate) run: Vec<String>,
    /// A module of the folder instead of a program ([`wasm`]).
    #[serde(default)]
    wasm: Option<String>,
    /// What the module may do ([`wasm::Capability`]).
    #[serde(default)]
    capabilities: Vec<String>,
    /// `false`: its entries need no drawings unless one says otherwise (`"graphics"` of an entry).
    #[serde(default = "yes")]
    graphics: bool,
}

fn first_api() -> u32 {
    1
}

/// The manifest of the plugin in folder `dir`, refused when it does not run with this API version or
/// names a module against the rules of WASM plugins ([`wasm::rules`]).
pub(crate) fn manifest(dir: &Path) -> Result<Manifest, String> {
    let path = dir.join(MANIFEST);
    let text = std::fs::read_to_string(&path).map_err(|e| tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e)))?;
    let m: Manifest = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    in_range(&m)?;
    if let Some(file) = &m.wasm {
        wasm::rules(file, &m.run, &m.capabilities).map_err(|e| in_manifest(dir, &e))?;
        return Ok(m);
    }
    let Some(first) = m.run.first() else {
        return Err(tr_fmt!("{}: the program to run is missing", path.display()));
    };
    program(dir, first)?;
    Ok(m)
}

/// Whether the plugin runs with this API version.
fn in_range(m: &Manifest) -> Result<(), String> {
    match m.api_max {
        Some(max) if max < API_VERSION || m.api > API_VERSION => {
            let kind = if m.api > API_VERSION { crate::ErrorKind::NeedsUpgrade } else { crate::ErrorKind::Refused };
            Err(crate::coded(kind, tr_fmt!("Plugin {} supports API {} to {}, this OpenECraft has API {}", m.info.id, m.api, max, API_VERSION)))
        }
        None if m.api > API_VERSION => Err(crate::coded(crate::ErrorKind::NeedsUpgrade, tr_fmt!("Plugin {} needs a newer OpenECraft (API {})", m.info.id, m.api))),
        _ => Ok(()),
    }
}

impl Manifest {
    pub(crate) fn abilities(&self) -> Abilities {
        let may = |c: wasm::Capability| self.capabilities.iter().any(|name| name == c.name());
        match self.wasm {
            Some(_) => Abilities::Sandbox { read: may(wasm::Capability::ReadProject), edit: may(wasm::Capability::EditProject) },
            None => Abilities::Everything,
        }
    }
}

/// The error `e` of the manifest in `dir`, with its kind.
fn in_manifest(dir: &Path, e: &str) -> String {
    crate::coded(crate::kind_of(e), format!("{}: {e}", dir.join(MANIFEST).display()))
}

/// The program `first` of a command line of the plugin in `dir`. One given by a relative path is a file of the plugin:
/// anywhere else (`..`, the current folder of the host) nobody judged it. A bare name is searched in `PATH`, and an absolute
/// path stays: both are outside the plugin and its digest.
pub(crate) fn program(dir: &Path, first: &str) -> Result<PathBuf, String> {
    use std::path::Component;
    let given = Path::new(first);
    if given.is_absolute() || (!first.contains(['/', '\\', ':']) && matches!(given.components().next(), Some(Component::Normal(_)))) {
        return Ok(given.to_path_buf());
    }
    let outside = || crate::coded(crate::ErrorKind::Refused, tr_fmt!("The program {} is no file in the folder of the plugin ({})", first, dir.display()));
    let mut inside = PathBuf::new();
    for part in given.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if inside.pop() => {}
            // Installing leaves out `.git`, and so does the digest; `:` names a drive or a hidden stream of a file.
            Component::Normal(name) if !name.eq_ignore_ascii_case(".git") && !first.contains(':') => inside.push(name),
            _ => return Err(outside()),
        }
    }
    // Absolute: the program is started in `dir`, where a path relative to the host's folder is another one.
    let file = std::path::absolute(dir).map_err(|_| outside())?.join(inside);
    if file.is_file() { Ok(file) } else { Err(outside()) }
}

/// Answer to `describe`: what the plugin offers.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Description {
    commands: Vec<CommandDesc>,
    checks: Vec<CheckDesc>,
    reports: Vec<ReportDesc>,
    exporters: Vec<ExporterDesc>,
    importers: Vec<ImporterDesc>,
    /// Imports into the open project: answered by `merge`.
    mergers: Vec<ImporterDesc>,
    /// Data only: the codes of the object classes, no requests.
    letter_schemes: Vec<LetterScheme>,
    /// Data only: numbering schemes of item numbers, no requests.
    numbering_schemes: Vec<crate::NumberingScheme>,
    /// Data only: navigators and lists of objects the host evaluates, no requests.
    views: Vec<openecraft_core::forms::ViewDef>,
    prompts: Vec<PromptDesc>,
    /// Data only: what symbols are in the simulation, no requests.
    device_models: Vec<crate::DeclaredDeviceModel>,
    /// The plugin answers `list_reports` with the reports it offers for the project asked
    /// about ([`Registry::report_source`]).
    report_source: bool,
    /// Data only: buttons in the ribbon for commands of the plugin.
    ribbon: Vec<RibbonDesc>,
    /// Answered by `pane`, a table like a report's.
    panes: Vec<PaneDesc>,
    /// Data only: user symbols as a project file stores them.
    symbols: Vec<openecraft_core::model::symlib::UserSymbol>,
    /// The events the plugin is told of with an `event` request: `changed`.
    events: Vec<EventDesc>,
    /// Code steps of report definitions: answered by `report_step` with the table.
    report_steps: Vec<StepDesc>,
    /// Machine translations of the project texts: answered by `translate` with one translation per line.
    translators: Vec<PaneDesc>,
    /// Data only: premade properties for the property gallery ([`Registry::gallery_property`]).
    gallery: Vec<openecraft_core::property_gallery::Entry>,
    /// Data only: kinds of records the plugin keeps in the project ([`Registry::record_kind`]).
    record_kinds: Vec<RecordKindDesc>,
    /// Kinds of operations ([`Registry::operation_kind`]): answered by `apply`.
    operations: Vec<OperationDesc>,
    /// Checks asked before objects are deleted: answered by `before_removal`.
    before_removal: Vec<RemovalDesc>,
    /// Editors for the values of properties: answered by `property_choices`, or with `dialog` by `property_form` and
    /// `property_value`.
    property_editors: Vec<PropertyEditorDesc>,
    /// PLCs outside the simulation: programs started once per run, talked to in JSON lines ([`gateway`]).
    plc_gateways: Vec<gateway::GatewayDesc>,
}

/// An event by its name, or with what it is told of ([`crate::ProjectEvent::only`]).
#[derive(Deserialize)]
#[serde(untagged)]
enum EventDesc {
    Name(String),
    Of {
        event: String,
        #[serde(default)]
        areas: Vec<String>,
        #[serde(default)]
        kinds: Vec<String>,
        #[serde(default)]
        objects: Vec<String>,
        /// Seconds: the events are gathered and sent as one `events` request at most once in this time ([`Outbox`]).
        #[serde(default)]
        interval: Option<f64>,
        /// Whether the `commands` of the answer to an event run on the project.
        #[serde(default)]
        edits: bool,
        /// Whether it is told of the steps it made that way.
        #[serde(default)]
        own: bool,
    },
}

/// The fields of an `event` request, and of an event of an `events` request.
fn event_value(ev: &crate::ProjectEvent) -> Value {
    let step = |s: &crate::EventStep| {
        let mut v = json!({ "seq": s.seq, "kind": s.kind, "origin": s.origin, "command": s.command });
        if let Some(c) = &s.cause {
            v["cause"] = json!({ "plugin": c.plugin, "seq": c.seq });
        }
        if let Some(o) = &s.operation {
            v["operation"] = json!(o);
        }
        v
    };
    let steps: Vec<Value> = ev.steps.iter().map(step).collect();
    json!({ "event": "changed", "revision": ev.revision, "pages": ev.pages, "enclosures": ev.enclosures, "areas": ev.areas, "everything": ev.everything, "steps": steps, "objects": ev.objects })
}

/// Most events an [`Outbox`] keeps; more become one of `everything`, as the log keeps no more steps.
const MAX_PENDING: usize = openecraft_core::history::MAX_STEPS;

/// The events of a plugin with an `interval`: gathered and sent in order as one `events` request once
/// the interval has passed since the first of them. A request that fails is sent again with the next
/// events; its error is the answer of the next event. Sent at once when the plugin is dropped.
struct Outbox {
    transport: Transport,
    interval: Duration,
    queue: std::sync::Mutex<Queue>,
    /// Held while a request is sent, so that requests go one after the other.
    sending: std::sync::Mutex<()>,
}

#[derive(Default)]
struct Queue {
    events: Vec<crate::ProjectEvent>,
    /// The last step the plugin was sent; `since` of the next request.
    since: u64,
    /// The last step of `events`.
    upto: u64,
    /// A send is waiting for the interval.
    waiting: bool,
    error: Option<String>,
}

impl Queue {
    /// More than [`MAX_PENDING`] events become one of `everything`.
    fn bound(&mut self) {
        if self.events.len() > MAX_PENDING {
            let revision = self.events.last().map_or(0, |e| e.revision);
            self.events = vec![crate::ProjectEvent { revision, everything: true, ..Default::default() }];
        }
    }
}

impl Outbox {
    fn new(transport: Transport, interval: Duration) -> Arc<Outbox> {
        Arc::new(Outbox { transport, interval, queue: Default::default(), sending: Default::default() })
    }

    fn push(self: &Arc<Self>, ev: &crate::ProjectEvent) -> Result<(), String> {
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        // The last step, not the highest: the log numbers its steps anew when it is cleared.
        if let Some(step) = ev.steps.last() {
            q.upto = step.seq;
        }
        q.events.push(ev.clone());
        q.bound();
        if !q.waiting {
            q.waiting = true;
            let (me, wait) = (Arc::downgrade(self), self.interval);
            std::thread::spawn(move || {
                std::thread::sleep(wait);
                if let Some(me) = me.upgrade() {
                    me.flush();
                }
            });
        }
        q.error.take().map_or(Ok(()), Err)
    }

    /// Sends what is gathered.
    fn flush(&self) {
        let _sending = self.sending.lock().unwrap_or_else(|e| e.into_inner());
        let (events, since, upto) = {
            let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.waiting = false;
            (std::mem::take(&mut q.events), q.since, q.upto)
        };
        if events.is_empty() {
            return;
        }
        let values: Vec<Value> = events.iter().map(event_value).collect();
        let sent = ask(&self.transport, json!({ "method": "events", "event": "changed", "since": since, "events": values }));
        let mut q = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        match sent {
            Ok(_) => q.since = upto,
            Err(e) => {
                let newer = std::mem::replace(&mut q.events, events);
                q.events.extend(newer);
                q.bound();
                q.error = Some(e);
            }
        }
    }
}

impl Drop for Outbox {
    fn drop(&mut self) {
        self.flush();
    }
}

#[derive(Deserialize)]
struct RemovalDesc {
    name: String,
    /// Whether it reads the drawings of the pages; without it, as the plugin's manifest says.
    #[serde(default)]
    graphics: Option<bool>,
    #[serde(default)]
    title: String,
    /// The kinds of object it is asked about; empty: all.
    #[serde(default)]
    kinds: Vec<String>,
}

#[derive(Deserialize)]
struct PropertyEditorDesc {
    name: String,
    /// Whether it reads the drawings of the pages; without it, as the plugin's manifest says.
    #[serde(default)]
    graphics: Option<bool>,
    #[serde(default)]
    title: String,
    keys: Vec<String>,
    #[serde(default)]
    dialog: bool,
}

#[derive(Deserialize)]
struct OperationDesc {
    #[serde(flatten)]
    command: CommandDesc,
    #[serde(default)]
    title: String,
    #[serde(default)]
    changes: Vec<String>,
}

/// The answer of `apply`: records to set and to delete, then a changed project; all of it optional.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Applied {
    records: Vec<Value>,
    deleted_records: Vec<u64>,
    project: Option<Value>,
    result: Value,
}

#[derive(Deserialize)]
struct RecordKindDesc {
    name: String,
    #[serde(flatten)]
    kind: openecraft_core::model::records::RecordKind,
}

#[derive(Deserialize)]
struct StepDesc {
    name: String,
    #[serde(default)]
    title: String,
    /// The parts of the project the step reads, as those of a report ([`ReportDesc::reads`]).
    #[serde(default)]
    reads: Vec<String>,
}

#[derive(Deserialize)]
struct PaneDesc {
    name: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    help: String,
}

#[derive(Deserialize)]
struct RibbonDesc {
    command: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    group: String,
}

#[derive(Deserialize)]
struct PromptDesc {
    name: String,
    /// Whether it reads the drawings of the pages; without it, as the plugin's manifest says.
    #[serde(default)]
    graphics: Option<bool>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    help: String,
    #[serde(default)]
    params: Vec<Param>,
}

#[derive(Deserialize)]
struct ReportDesc {
    name: String,
    /// Whether it reads the drawings of the pages; without it, as the plugin's manifest says.
    #[serde(default)]
    graphics: Option<bool>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    keywords: Vec<String>,
    /// The parts of the project (`layout`, `parts`, `pages`, `rest`) and of its analysis (`connections`, `nets`) the
    /// report reads; without them, or with a name the host does not know, it reads everything.
    #[serde(default)]
    reads: Vec<String>,
}

/// A report of the plugin, run by the request `report` with its name; `graphics`: the plugin's
/// default for an entry without the field (`plugin.json`).
fn add_report(reg: &mut Registry, transport: &Transport, r: ReportDesc, graphics: bool) {
    let (t, name, g) = (transport.clone(), r.name.clone(), r.graphics.unwrap_or(graphics));
    let areas = declared_areas(&r.reads).unwrap_or_default();
    reg.report(r.name.clone(), text(r.title, &r.name), move |prj, an| {
        let mut request = json!({ "method": "report", "name": name, "project": project_value(prj, g)? });
        add_analysis(&mut request, &Reader::plain(prj, an), &areas);
        report_table(ask(&t, request)?, prj.pages.len())
    })
    .keywords(r.keywords);
    // Declared reads: the plugin gets the project with only those areas, and the table is kept while they stay.
    if let Some(areas) = declared_areas(&r.reads) {
        let (t, name, declared) = (transport.clone(), r.name.clone(), areas.clone());
        reg.reads(&areas, None, move |rd| {
            let view = rd.view(&declared);
            let mut request = json!({ "method": "report", "name": name, "project": project_value(&view, g)? });
            let pages = view.pages.len().max(add_analysis(&mut request, rd, &declared));
            report_table(ask(&t, request)?, pages)
        });
    }
}

/// The reports the plugin offers for a project (`list_reports`), each run like a fixed one;
/// none when the plugin fails to answer, so that the other reports stay listed. Names that
/// are not snake_case are left out.
fn project_reports(transport: &Transport, prj: &Project, graphics: bool) -> Vec<crate::Report> {
    #[derive(Deserialize)]
    struct Answer {
        reports: Vec<ReportDesc>,
    }
    let answer = project_value(prj, graphics).and_then(|project| ask(transport, json!({ "method": "list_reports", "project": project })));
    let Some(answer) = answer.ok().and_then(|a| serde_json::from_value::<Answer>(a).ok()) else {
        return Vec::new();
    };
    let mut reg = Registry::default();
    for r in answer.reports.into_iter().filter(|r| crate::is_snake_case(&r.name)) {
        add_report(&mut reg, transport, r, graphics);
    }
    reg.reports
}

/// The areas of `names`, when every one is a part of the project or of its analysis the host sends.
fn declared_areas(names: &[String]) -> Option<Vec<Area>> {
    if names.is_empty() {
        return None;
    }
    names
        .iter()
        .map(|n| match n.as_str() {
            "layout" => Some(Area::Layout),
            "parts" => Some(Area::Parts),
            "pages" => Some(Area::Pages),
            "rest" => Some(Area::Rest),
            "connections" => Some(Area::SentConnections),
            "nets" => Some(Area::SentNets),
            _ => None,
        })
        .collect()
}

/// Adds what `areas` name of the analysis to a request (`analysis`); a request without such an area stays as it was.
/// Returns the number of pages these rows name: a target may lead there although the entry reads no pages.
fn add_analysis(request: &mut Value, rd: &Reader, areas: &[Area]) -> usize {
    let mut pages = 0;
    if areas.contains(&Area::SentConnections) {
        let rows = rd.sent_connections();
        pages = rows.iter().flat_map(|c| [c.from.page, c.to.page].into_iter().chain(c.wires.iter().map(|w| w.page))).map(|p| p + 1).fold(pages, usize::max);
        request["analysis"]["connections"] = json!(rows);
    }
    if areas.contains(&Area::SentNets) {
        let rows = rd.sent_nets();
        pages = rows.iter().flat_map(|n| n.points.iter().map(|p| p.page).chain(n.wires.iter().map(|w| w.page))).map(|p| p + 1).fold(pages, usize::max);
        request["analysis"]["nets"] = json!(rows);
    }
    pages
}

/// The name of what the check `name` of the module with the hash `module` gets of `rd`: all its issues depend on besides
/// the language and the settings, which the wire numbers sent may follow.
fn sent_key(module: &str, name: &str, rd: &Reader, areas: &[Area], graphics: bool) -> Option<String> {
    let connections = areas.contains(&Area::SentConnections).then(|| rd.sent_connections());
    let nets = areas.contains(&Area::SentNets).then(|| rd.sent_nets());
    openecraft_core::store::results::content_key(&rd.view(areas), graphics, &(module, name, graphics, connections, nets))
}

/// The table of a `report` answer; a target on a page the project does not have leads nowhere.
fn report_table(answer: Value, pages: usize) -> Result<Table, String> {
    #[derive(Deserialize)]
    struct Answer {
        headers: Vec<String>,
        #[serde(default)]
        rows: Vec<Vec<String>>,
        /// Per row.
        #[serde(default)]
        targets: Vec<Option<TargetDesc>>,
    }
    let a: Answer = decode(answer)?;
    let mut table = Table::new(a.headers);
    let mut targets = a.targets.into_iter();
    for row in a.rows {
        let target = targets.next().flatten().filter(|t| t.page < pages).map(|t| (t.page, t.item));
        table.push(row, target);
    }
    Ok(table)
}

/// The table of a `report_step` answer. The widths, the total rows, the columns they do not sum and those of device
/// tags are those the answer gives, else those of the table `sent` as long as the columns are the same.
fn step_table(sent: &Table, answer: Value, pages: usize) -> Result<Table, String> {
    fn given<T: for<'a> Deserialize<'a>>(answer: &Value, key: &str) -> Result<Option<T>, String> {
        answer.get(key).filter(|v| !v.is_null()).cloned().map(decode).transpose()
    }
    let widths: Option<Vec<f32>> = given(&answer, "widths")?;
    let sum_rows: Option<usize> = given(&answer, "sum_rows")?;
    let columns = |key: &str| given::<Vec<usize>>(&answer, key);
    let (not_summed, tags, links) = (columns("not_summed")?, columns("tag_columns")?, columns("device_link_columns")?);
    let mut t = report_table(answer, pages)?;
    let same = t.header_texts() == sent.header_texts();
    if let Some(widths) = widths.or_else(|| same.then(|| sent.widths.clone())) {
        t.widths = widths;
    }
    t.sum_rows = sum_rows.unwrap_or(if same { sent.sum_rows } else { 0 });
    let kept = |given: Option<Vec<usize>>, sent: &[usize]| given.unwrap_or_else(|| if same { sent.to_vec() } else { Vec::new() });
    t.not_summed = kept(not_summed, &sent.not_summed);
    t.tag_columns = kept(tags, &sent.tag_columns);
    t.device_link_columns = kept(links, &sent.device_link_columns);
    Ok(t)
}

#[derive(Deserialize)]
struct CommandDesc {
    name: String,
    /// Whether it reads the drawings of the pages; without it, as the plugin's manifest says.
    #[serde(default)]
    graphics: Option<bool>,
    #[serde(default)]
    help: String,
    #[serde(default)]
    params: Vec<Param>,
    #[serde(default)]
    effect: Effect,
    /// `false` for a command that reads no project (only data of its own): it runs before a
    /// project is open.
    #[serde(default = "yes")]
    needs_project: bool,
    /// The right per function the command needs (roadmap 4.11), e.g. `edit_library`.
    #[serde(default)]
    right: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
struct CheckDesc {
    name: String,
    /// Whether it reads the drawings of the pages; without it, as the plugin's manifest says.
    #[serde(default)]
    graphics: Option<bool>,
    #[serde(default)]
    title: String,
    /// What its messages mean and how to fix them, shown beside each message.
    #[serde(default)]
    explanation: Option<String>,
    /// `local` or `global` (default): see `openecraft_core::ext::Scope`.
    #[serde(default)]
    scope: openecraft_core::ext::Scope,
    /// The plugin answers a `check` request with `pages` (their indices) with the issues on those
    /// pages only: a run on some pages asks it about those, in one request (the check is local then).
    #[serde(default)]
    pages: bool,
    /// The parts of the project the check reads, as those of a report ([`ReportDesc::reads`]).
    #[serde(default)]
    reads: Vec<String>,
    /// The trade of the check (`electrical`, `fluid`, …; empty: every trade), see `openecraft_core::ext::Check::trade`.
    #[serde(default)]
    trade: String,
}

/// The issues of a `check` answer.
fn check_issues(mut answer: Value, pages: usize) -> Result<Vec<Issue>, String> {
    let found: Vec<IssueDesc> = decode(answer.get_mut("issues").map(Value::take).unwrap_or(json!([])))?;
    Ok(found.into_iter().map(|d| issue(d, pages)).collect())
}

#[derive(Deserialize)]
struct ExporterDesc {
    name: String,
    /// Whether it reads the drawings of the pages; without it, as the plugin's manifest says.
    #[serde(default)]
    graphics: Option<bool>,
    #[serde(default)]
    title: String,
    extension: String,
    #[serde(default)]
    params: Vec<Param>,
    /// The characters the target accepts in names; the plugin maps the rest and
    /// lists what it changed under `changed` of its answer.
    #[serde(default)]
    accepts: Option<Charset>,
    /// The plugin translates by itself into the languages of its parameter `languages`.
    #[serde(default)]
    own_languages: bool,
}

#[derive(Deserialize)]
struct ImporterDesc {
    name: String,
    #[serde(default)]
    title: String,
    extensions: Vec<String>,
    #[serde(default)]
    params: Vec<Param>,
    /// The plugin answers the request `import_notes`.
    #[serde(default)]
    notes: bool,
}

pub struct External {
    info: Info,
    transport: Transport,
    /// Whether its entries read drawings unless they say otherwise (`"graphics"` of the manifest).
    graphics: bool,
    /// Its folder, where its PLC gateways start.
    dir: PathBuf,
    /// Asked before each start of one of its programs.
    unchanged: Unchanged,
    /// Its command line, of `plugin.json`.
    pub(crate) run: Vec<String>,
    /// In a sandbox its entries never get more of the project than they declared.
    pub(crate) abilities: Abilities,
    /// The hash of its module, for one in the sandbox: with the requests it is all its answers depend on, so the findings
    /// of its checks can be kept in the project folder. None for a program, which may read anything.
    module: Option<String>,
}

impl External {
    pub fn new(info: Info, transport: Transport) -> External {
        External { info, transport, graphics: true, dir: PathBuf::from("."), unchanged: may_change(), run: Vec::new(), abilities: Abilities::Everything, module: None }
    }

    /// The plugin in folder `dir`, whose programs start only while `unchanged` says so.
    pub fn open(dir: &Path, unchanged: Unchanged) -> Result<External, String> {
        let m = manifest(dir)?;
        let abilities = m.abilities();
        if let Some(file) = &m.wasm {
            let read = |file: &str| std::fs::read(dir.join(file)).map_err(|e| tr_fmt!("Cannot read {}: {}", file, openecraft_i18n::io_error(&e)));
            let (transport, module) = wasm::transport(&read, file, &m.run, &m.capabilities).map_err(|e| in_manifest(dir, &e))?;
            // The module is in memory from here on: what was read is what the gate judged.
            unchanged()?;
            return Ok(External { graphics: m.graphics, dir: dir.to_path_buf(), unchanged, abilities, module: Some(module), ..External::new(m.info, transport) });
        }
        let transport = process(dir.to_path_buf(), m.run.clone(), TIMEOUT, unchanged.clone());
        Ok(External { graphics: m.graphics, dir: dir.to_path_buf(), unchanged, run: m.run, ..External::new(m.info, transport) })
    }

    pub fn id(&self) -> &str {
        &self.info.id
    }

    /// What the ZIP archive `name` of a WASM plugin says about it: `plugin.json`, in the archive or in a folder of it, the
    /// files of that folder and what `judge` says of them. Nothing of the module is read.
    fn read_archive(name: &str, bytes: &[u8], judge: Judge) -> Result<(Manifest, ArchiveFiles, Signature), String> {
        let all = openecraft_core::zip::read_zip(bytes)?;
        let folder = all.iter().filter_map(|(name, _)| name.strip_suffix(MANIFEST).filter(|f| f.is_empty() || f.ends_with('/'))).min_by_key(|f| f.len());
        let folder = folder.ok_or_else(|| tr_fmt!("The archive has no {}", MANIFEST))?.to_string();
        let below = |(name, data): (String, Vec<u8>)| Some((name.strip_prefix(&folder).filter(|n| !n.is_empty() && !n.ends_with('/'))?.to_string(), data));
        let archive = ArchiveFiles { name: name.into(), files: all.into_iter().filter_map(below).collect() };
        let m: Manifest = serde_json::from_slice(&archived_file(&archive, MANIFEST)?).map_err(|e| format!("{MANIFEST}: {e}"))?;
        in_range(&m)?;
        if m.wasm.is_none() {
            return Err(tr_fmt!("Plugin {} is a program: only WASM plugins are loaded from a file", m.info.id));
        }
        let signature = judge(&archive)?;
        Ok((m, archive, signature))
    }

    /// The plugin of the ZIP archive `name` as it describes itself, without its module: for the question whether to load it.
    pub(crate) fn describe_archive(name: &str, bytes: Vec<u8>, judge: Judge) -> Result<(Info, Archive), String> {
        let (m, _, signature) = Self::read_archive(name, &bytes, judge)?;
        let abilities = m.abilities();
        Ok((m.info, Archive { bytes, author: m.author, signature, abilities }))
    }

    /// The WASM plugin of the ZIP archive `name`: `plugin.json` with its module beside it, in the archive or in a folder
    /// of it. `judge` looks at the files of that folder before the module is read.
    pub(crate) fn from_archive(name: &str, bytes: Vec<u8>, judge: Judge) -> Result<(External, Archive), String> {
        let (m, archive, signature) = Self::read_archive(name, &bytes, judge)?;
        let file = m.wasm.clone().unwrap_or_default();
        let (transport, module) = wasm::transport(&|file| archived_file(&archive, file), &file, &m.run, &m.capabilities)?;
        let abilities = m.abilities();
        let plugin = External { graphics: m.graphics, abilities, module: Some(module), ..External::new(m.info, transport) };
        Ok((plugin, Archive { bytes, author: m.author, signature, abilities }))
    }
}

/// The file `file` of the plugin in an archive.
fn archived_file(archive: &ArchiveFiles, file: &str) -> Result<Vec<u8>, String> {
    let found = archive.files.iter().find(|(name, _)| name == file);
    found.map(|(_, data)| data.clone()).ok_or_else(|| tr_fmt!("The archive has no {}", file))
}

impl External {
    fn add_property_editor(&self, reg: &mut Registry, e: PropertyEditorDesc) {
        let of = (self.transport.clone(), e.name.clone(), e.graphics.unwrap_or(self.graphics));
        let (title, keys): (_, Vec<&str>) = (text(e.title, &e.name), e.keys.iter().map(String::as_str).collect());
        if !e.dialog {
            reg.property_choices(e.name, title, &keys, move |q| {
                #[derive(Deserialize)]
                struct Answer {
                    choices: Vec<PropertyChoice>,
                }
                let a: Answer = decode(ask_editor(&of, "property_choices", q, None)?)?;
                Ok(a.choices)
            });
            return;
        }
        let form = of.clone();
        reg.property_dialog(e.name, title, &keys, move |q| decode(ask_editor(&form, "property_form", q, None)?), move |q, fields| {
            let answer = ask_editor(&of, "property_value", q, Some(fields))?;
            answer.get("value").and_then(Value::as_str).map(str::to_string).ok_or_else(|| tr_fmt!("Invalid answer of the plugin: {}", "value"))
        });
    }

    fn add_operation(&self, reg: &mut Registry, o: OperationDesc, own: &crate::builtin::records::Kinds) {
        let (c, t, kinds, id) = (o.command, self.transport.clone(), own.clone(), self.info.id.clone());
        let (name, g) = (c.name.clone(), c.graphics.unwrap_or(self.graphics));
        let changes: Vec<&str> = o.changes.iter().map(String::as_str).collect();
        reg.operation_kind(c.name.clone(), (text(o.title, &c.name), text(c.help, &c.name)), c.params, &changes, move |ctx, args| {
            let a: Applied = decode(ask(&t, json!({ "method": "apply", "name": name, "params": args.0, "project": project_value(ctx.project(), g)? }))?)?;
            if let Some(changed) = a.project {
                crate::host::edit_copy(ctx, |p| {
                    *p = answered_project(p, changed, g)?;
                    Ok(())
                })?;
            }
            for record in a.records {
                let mut record: serde_json::Map<String, Value> = decode(record)?;
                // The kind by its name in the plugin.
                if let Some(kind) = record.get("kind").and_then(Value::as_str).filter(|k| !k.contains('.')) {
                    let key = format!("{id}.{kind}");
                    record.insert("kind".into(), key.into());
                }
                crate::builtin::records::set_record(ctx, &crate::params::Args(&record), &kinds)?;
            }
            for id in a.deleted_records {
                crate::builtin::records::delete_record(ctx, id, &kinds)?;
            }
            Ok(a.result)
        })
        .effect(c.effect);
        if let Some(right) = &c.right {
            reg.right(right);
        }
    }
}

/// The lists of a page whose elements are read one by one when the page does not read.
const PAGE_LISTS: [&str; 9] = ["symbols", "wires", "texts", "junctions", "conn_defs", "cable_defs", "macro_boxes", "structure_boxes", "regions"];

/// The project of an importer's answer. When it does not read, the elements of its pages that do not are left out, each
/// with a sentence in `left_out`, and a page that does not read without them either. A project that does not read
/// without its pages is refused.
fn readable_project(mut project: Value, left_out: &mut Vec<String>) -> Result<Project, String> {
    let whole = match Project::from_json(&project.to_string()) {
        Ok(p) => return Ok(p),
        Err(e) => e,
    };
    let refused = || tr_fmt!("Invalid answer of the plugin: {}", whole);
    let pages = project.get_mut("pages").and_then(Value::as_array_mut).map(std::mem::take).ok_or_else(refused)?;
    // Each page is tried alone, on a project without what is large and no page needs to be read.
    let mut frame = project.clone();
    for key in ["parts", "symbols", "macros"] {
        frame.as_object_mut().and_then(|o| o.remove(key));
    }
    if [&project, &frame].iter().any(|p| Project::from_json(&p.to_string()).is_err()) {
        return Err(refused());
    }
    let read = |page: &Value| {
        let mut probe = frame.clone();
        probe["pages"] = json!([page]);
        Project::from_json(&probe.to_string()).map(drop)
    };
    let mut kept = Vec::with_capacity(pages.len());
    for (index, mut page) in pages.into_iter().enumerate() {
        if read(&page).is_ok() {
            kept.push(page);
            continue;
        }
        let name = element_name(&page);
        let lists: Vec<_> = PAGE_LISTS.iter().filter_map(|key| page.get_mut(*key).and_then(Value::as_array_mut).map(|a| (*key, std::mem::take(a)))).collect();
        if let Err(e) = read(&page) {
            left_out.push(tr_fmt!("Left out, not readable: {}: {}", format!("pages[{index}] {name}").trim_end(), reason(&e, "pages[0]")));
            continue;
        }
        // Each list on the page without the others: whole first, its elements only when that does not read.
        let mut readable = Vec::with_capacity(lists.len());
        for (key, items) in lists {
            let mut probe = page.clone();
            probe[key] = Value::Array(items);
            let whole = read(&probe).is_ok();
            let items = probe[key].take();
            if whole {
                readable.push((key, items));
                continue;
            }
            let mut good = Vec::new();
            for (i, item) in items.as_array().into_iter().flatten().enumerate() {
                probe[key] = json!([item]);
                match read(&probe) {
                    Ok(()) => good.push(item.clone()),
                    Err(e) => left_out.push(tr_fmt!("Left out, not readable: {}: {}", format!("pages[{index}] {name} {key}[{i}] {}", element_name(item)).trim_end(), reason(&e, &format!("{key}[0]")))),
                }
            }
            readable.push((key, Value::Array(good)));
        }
        for (key, items) in readable {
            page[key] = items;
        }
        kept.push(page);
    }
    project["pages"] = Value::Array(kept);
    Project::from_json(&project.to_string()).map_err(|e| tr_fmt!("Invalid answer of the plugin: {}", e))
}

/// What names an element of an answer to the user: its name, designation or id.
fn element_name(v: &Value) -> String {
    ["name", "number", "key", "tag", "id"].iter().find_map(|k| v.get(*k).filter(|x| x.is_string() || x.is_number())).map(|x| x.as_str().map_or_else(|| x.to_string(), String::from)).unwrap_or_default()
}

/// The error of the element at `place` of a probe, without the place, which is not the one in the answer.
fn reason<'a>(error: &'a str, place: &str) -> &'a str {
    error.split_once(place).map_or(error, |(_, rest)| rest.trim_start_matches(['.', ':', ' ']))
}

/// The process of a plugin program: started in the plugin folder, JSON in UTF-8 on
/// stdin and stdout (Python is told so: on Windows it would use the ANSI code page and
/// garble every non-ASCII character of the project).
fn command(dir: &Path, program: &Path, args: &[String]) -> std::process::Command {
    let mut c = std::process::Command::new(program);
    c.args(args)
        .current_dir(dir)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        // Its cache files would change the folder of the plugin.
        .env("PYTHONDONTWRITEBYTECODE", "1")
        // The language of the editor: the command line takes its own from here (`openecraft_i18n::system_lang`),
        // so that a plugin that runs it, or reads the variable itself, answers in the language of the editor.
        .env("LC_MESSAGES", openecraft_i18n::lang().code())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    // It goes before `LC_MESSAGES`: as `LANG` it holds for all but the language.
    if let Some(all) = std::env::var_os("LC_ALL").filter(|v| !v.is_empty()) {
        c.env("LANG", all).env_remove("LC_ALL");
    }
    c
}

/// Program to try when `program` is not installed: `python3` is called `python` on
/// Windows.
fn alternative(program: &Path) -> Option<PathBuf> {
    (program.as_os_str() == "python3").then(|| PathBuf::from("python"))
}

/// Runs the program once per request; stops it after `timeout` (an event sooner: [`time_for`]).
fn process(dir: PathBuf, run: Vec<String>, timeout: Duration, unchanged: Unchanged) -> Transport {
    Arc::new(move |request: &Value| {
        unchanged()?;
        let timeout = time_for(request, timeout);
        let program = program(&dir, &run[0])?;
        let started = match command(&dir, &program, &run[1..]).spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => match alternative(&program) {
                Some(other) => command(&dir, &other, &run[1..]).spawn(),
                None => Err(e),
            },
            other => other,
        };
        let mut child = started.map_err(|e| tr_fmt!("Cannot start {}: {}", program.display(), openecraft_i18n::io_error(&e)))?;
        // Request and answers flow at the same time, so a program that answers before it
        // has read everything does not block.
        let (stdin, request) = (child.stdin.take(), request.to_string());
        let writer = std::thread::spawn(move || stdin.map(|mut s| s.write_all(request.as_bytes())));
        let read = |pipe: Option<Box<dyn Read + Send>>| {
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                if let Some(mut p) = pipe {
                    let _ = p.read_to_end(&mut buf);
                }
                buf
            })
        };
        let stdout = read(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
        let stderr = read(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
        let deadline = Instant::now() + timeout;
        let status = loop {
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) => break status,
                None if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
                None => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(crate::coded(crate::ErrorKind::Cancelled, tr_fmt!("The plugin program did not answer within {} s and was stopped", timeout.as_secs())));
                }
            }
        };
        let _ = writer.join();
        let (stdout, stderr) = (stdout.join().unwrap_or_default(), stderr.join().unwrap_or_default());
        if !status.success() {
            return Err(tr_fmt!("The plugin program failed: {}", String::from_utf8_lossy(&stderr).trim()));
        }
        serde_json::from_slice(&stdout).map_err(|e| tr_fmt!("Invalid answer of the plugin: {}", e))
    })
}

/// What the project model of this host supports; sent with every request.
pub const PROJECT_FEATURES: &[&str] = &[
    "directional_pin_contacts",
    "explicit_wire_junctions",
    "directed_junction_paths",
    "fluid_port_roles",
    "wire_hide_labels",
    "scoped_connections",
    "device_box_roles",
    "device_box_outline",
    "product_designation_fields",
    "function_text_fields",
    "function_part_selection",
    "property_blocks",
    "wire_type",
    "physical_wire_routes",
    "multi_channel_plc",
    "linked_plc_channels",
    "plc_channel_indices",
    "explicit_panel_mounts",
    "individual_panel_terminals",
    "explicit_panel_geometry",
    "mounting_planes",
    "internal_separation",
    "cached_impossible_routes",
    "literal_part_quantities",
    "material_ownership",
    "portable_macro_materials",
    "explicit_macro_part_additions",
    "portable_cables",
    "per_wire_junctions",
    "macro_definition_parameters",
    "parallel_cable_cores",
    "page_property_blocks",
    "page_template_values",
    "page_frame_fields",
    "function_cable_references",
    "cable_property_blocks",
    "placed_wire_labels",
    "wire_cross_section_labels",
    "explicit_panel_rotations",
    "function_cross_references",
    "function_io_points",
    "plot_frame_artwork",
    "title_block_images",
    "form_customization",
    "simulation_scenarios",
    "library_standards",
    "connection_source_target",
    "plot_frame_numbering",
    "analysis_reads",
    "item_numbers",
];

/// Sends a request; `{"error": …}` becomes an error, of the kind its optional `code` names
/// (`not_found`, `locked`, …; another or none: `failed`). Every request names the
/// language the host generates its texts in.
fn ask(transport: &Transport, mut request: Value) -> Result<Value, String> {
    request["api"] = API_VERSION.into();
    request["project_features"] = json!(PROJECT_FEATURES);
    request["lang"] = openecraft_i18n::lang().code().into();
    let answer = transport(&request)?;
    match answer.get("error") {
        Some(e) => {
            let message = e.as_str().map(String::from).unwrap_or_else(|| e.to_string());
            let kind = answer.get("code").and_then(Value::as_str).map(crate::ErrorKind::from_code).unwrap_or_default();
            Err(crate::coded(kind, message))
        }
        None => Ok(answer),
    }
}

/// The project as plugins get it: the structures in the text form (the defined identifiers,
/// `entries`), without the hidden ids, which stay with the host. Without `graphics` every page is
/// in the engineering form, those of revisions and baselines and those of inactive model options
/// too: without its drawing, so that none on disk is loaded (snapshots share the files of pages).
/// An error for a project with a drawing that cannot be read: the plugin would work on one
/// without it.
fn project_value(prj: &Project, graphics: bool) -> Result<Value, String> {
    let mut v = if graphics { serde_json::to_value(prj) } else { graphics_apart(|| serde_json::to_value(prj)) }.map_err(|e| e.to_string())?;
    if let Some(map) = v.as_object_mut() {
        if prj.structures.is_default() {
            map.remove("structures");
        } else {
            map.insert("structures".into(), serde_json::to_value(prj.structures.template()).unwrap_or_default());
        }
    }
    let numbers = wire_numbers(prj);
    for (pg, page) in prj.pages.iter().zip(pages_mut(&mut v)) {
        for w in wires_mut(page) {
            if let Some((number, fixed)) = w["id"].as_u64().and_then(|id| numbers.get(&(pg.id, id))) {
                w["number"] = json!(number);
                if *fixed {
                    w["number_fixed"] = json!(true);
                }
            }
        }
    }
    Ok(v)
}

/// The number of every numbered wire and whether it is set by hand, by (page ID, wire ID):
/// plugins read it on `wires[].number` / `number_fixed` as before plan 2.20, a mirror of
/// the number of its connection (`conn_defs[].number`).
fn wire_numbers(prj: &Project) -> std::collections::HashMap<(u64, u64), (String, bool)> {
    use openecraft_core::{conndef, wirenum};
    let mut out = std::collections::HashMap::new();
    if !prj.pages.iter().any(|pg| pg.conn_defs.iter().any(|c| !c.number.is_empty()) || pg.wires.iter().any(|w| w.has_legacy_number())) {
        return out;
    }
    let open = openecraft_core::netlist::Netlist::build(prj, false);
    let index = conndef::Index::new(prj, 0..prj.pages.len());
    for unit in open.nets.iter().flat_map(|n| wirenum::units_of(prj, n)) {
        let number = wirenum::number_in(prj, &index, &unit);
        if !number.is_empty() {
            let fixed = wirenum::fixed_in(prj, &index, &unit);
            out.extend(unit.wires.iter().map(|&(pi, id)| ((prj.pages[pi].id, id), (number.clone(), fixed))));
        }
    }
    out
}

fn pages_mut(v: &mut Value) -> impl Iterator<Item = &mut Value> {
    v.get_mut("pages").and_then(Value::as_array_mut).into_iter().flatten()
}

fn wires_mut(page: &mut Value) -> impl Iterator<Item = &mut Value> {
    page.get_mut("wires").and_then(Value::as_array_mut).into_iter().flatten()
}

/// The project a command answered with: the hidden ids of the structure identifiers come
/// from the project that was sent, by aspect and identifier, and it goes on as the
/// working copy that was sent (`openecraft_core::working_copy`). A wire number the plugin
/// changed ([`project_value`]) becomes the number of the wire's connection (of several
/// wires of one connection, the last); an empty one takes none away. Its pages keep the drawings
/// of those sent (on disk stays on disk, [`Project::keep_drawings_of`]): all of them where the
/// plugin got the engineering form (without `graphics`), which may answer none, else those the
/// answer holds unchanged by hash.
fn answered_project(sent: &Project, mut answer: Value, graphics: bool) -> Result<Project, String> {
    let numbers = wire_numbers(sent);
    // A number a wire of the sent project still carries (a project not normalized) is set again, not stripped away.
    let legacy: std::collections::HashSet<(u64, u64)> = sent.pages.iter().flat_map(|pg| pg.wires.iter().filter(|w| w.has_legacy_number()).map(move |w| (pg.id, w.id))).collect();
    let mut changed = Vec::new();
    for page in pages_mut(&mut answer) {
        let pid = page["id"].as_u64().unwrap_or_default();
        for w in wires_mut(page) {
            let id = w["id"].as_u64().unwrap_or_default();
            let got = numbers.get(&(pid, id)).map_or(("", false), |(n, f)| (n.as_str(), *f));
            let given = (w["number"].as_str().unwrap_or_default(), w["number_fixed"].as_bool().unwrap_or_default());
            if !given.0.is_empty() && (given != got || legacy.contains(&(pid, id))) {
                changed.push((pid, id, given.0.to_string(), given.1));
            }
            if let Some(w) = w.as_object_mut() {
                w.remove("number");
                w.remove("number_fixed");
            }
        }
    }
    let mut prj = Project::read_json(&answer.to_string()).map_err(|e| tr_fmt!("Invalid answer of the plugin: {}", e))?;
    prj.keep_drawings_of(sent, !graphics).map_err(|page| tr_fmt!("The plugin answered with a drawing of page {}, which it was sent without (graphics: false)", page))?;
    prj.structures.carry_ids(&sent.structures);
    follow_block_names(&mut prj, sent);
    prj.fix_next_id();
    prj.go_on_as(&sent.working_copy());
    prj.normalize();
    if !changed.is_empty() {
        let open = openecraft_core::netlist::Netlist::build(&prj, false);
        for (pid, id, number, fixed) in changed {
            let Some(pi) = prj.pages.iter().position(|pg| pg.id == pid) else { continue };
            let wires = openecraft_core::wirenum::unit_of_wire(&prj, &open, id).map_or_else(|| vec![(pi, id)], |u| u.wires);
            openecraft_core::conndef::set_number(&mut prj, &wires, &number, fixed);
        }
    }
    Ok(prj)
}

/// A plugin names the report block of a page by `report.block`, as before the IDs (roadmap 2.33): a name it changed
/// decides over the ID it handed back, and a block it wrote without its ID is the one of its name in `sent`.
/// Opening the answer links the rest.
fn follow_block_names(prj: &mut Project, sent: &Project) {
    let had: std::collections::HashSet<u64> = prj.report_blocks.iter().map(|b| b.id).collect();
    for b in prj.report_blocks.iter_mut().filter(|b| b.id == 0) {
        b.id = sent.report_blocks.iter().find(|o| o.name == b.name && !had.contains(&o.id)).map_or(0, |o| o.id);
    }
    let blocks = prj.report_blocks.clone();
    let renamed = |pg: &openecraft_core::model::Page| {
        pg.report.as_ref().is_some_and(|r| r.block_id != 0 && (r.block.is_empty() || blocks.iter().any(|b| b.name == r.block) && !blocks.iter().any(|b| b.id == r.block_id && b.name == r.block)))
    };
    for r in prj.whole_pages_mut_if(renamed).filter_map(|pg| pg.report.as_mut()) {
        r.block_id = 0;
    }
}

fn decode<T: for<'a> Deserialize<'a>>(v: Value) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| tr_fmt!("Invalid answer of the plugin: {}", e))
}

fn text(s: String, name: &str) -> Text {
    Text::Owned(if s.is_empty() { name.to_string() } else { s })
}

/// The answer of a property editor to `method`; `fields`: its dialog filled in. The editor is given by the transport of its
/// plugin, its name and whether it reads drawings.
fn ask_editor((t, name, graphics): &(Transport, String, bool), method: &str, q: &PropertyAsk, fields: Option<&Args>) -> Result<Value, String> {
    let objects: Vec<String> = q.objects.iter().map(|o| openecraft_core::schema::path::reference(q.prj, o)).collect();
    let mut request = json!({ "method": method, "name": name, "objects": objects, "key": q.key, "value": q.value, "project": project_value(q.prj, *graphics)? });
    if let Some(fields) = fields {
        request["fields"] = json!(fields.0);
    }
    ask(t, request)
}

/// The targets of the rows of a table as the plugin answers them (`report_table`).
fn table_targets(table: &Table) -> Vec<Value> {
    table.targets.iter().map(|t| t.map_or(Value::Null, |(page, item)| json!({ "page": page, "item": item }))).collect()
}

/// The answer of the plugin to `report_step` for the table of a definition, sent with `prj`: the whole project or a
/// view of it, which may hold none of its pages; `graphics` as of [`project_value`], `analysis` as of [`add_analysis`]. A
/// target may lead to the pages sent and to those the table or the analysis names: to count the pages of the project
/// would read them, and a definition that is only a step declares what the step does.
fn ask_step(t: &Transport, name: &str, table: &Table, (prj, graphics): (&Project, bool), analysis: Option<(&Reader, &[Area])>) -> Result<Table, String> {
    let headers: Vec<&str> = table.headers.iter().map(crate::params::text).collect();
    let mut request = json!({
        "method": "report_step", "name": name, "headers": headers, "rows": table.rows, "targets": table_targets(table),
        "widths": table.widths, "sum_rows": table.sum_rows, "not_summed": table.not_summed,
        "tag_columns": table.tag_columns, "device_link_columns": table.device_link_columns, "project": project_value(prj, graphics)?
    });
    let named = table.targets.iter().flatten().map(|(page, _)| page + 1).max().unwrap_or_default();
    let read = analysis.map_or(0, |(rd, areas)| add_analysis(&mut request, rd, areas));
    let pages = prj.pages.len().max(named).max(read);
    step_table(table, ask(t, request)?, pages)
}

/// Where a row of a report leads: a page (index in `pages`) and an item on it.
#[derive(Deserialize)]
struct TargetDesc {
    page: usize,
    #[serde(default)]
    item: u64,
}

#[derive(Deserialize)]
struct IssueDesc {
    #[serde(default)]
    severity: String,
    message: String,
    page: Option<usize>,
    item: Option<u64>,
    /// Further objects of the finding and what tells it apart: both make its key.
    #[serde(default)]
    objects: Vec<u64>,
    /// The numbers of the project's parts it is about.
    #[serde(default)]
    parts: Vec<String>,
    discriminator: Option<String>,
    /// A command of the plugins that removes the finding.
    fix: Option<FixDesc>,
}

#[derive(Deserialize)]
struct FixDesc {
    title: String,
    command: String,
    #[serde(default)]
    args: Value,
}

/// An issue of the plugin; `page` alone points at the page (item 0), a page the
/// project does not have at nothing.
fn issue(d: IssueDesc, pages: usize) -> Issue {
    let severity = Severity::from_key(&d.severity).unwrap_or(Severity::Warning);
    let target = d.page.filter(|p| *p < pages).map(|p| (p, d.item.unwrap_or(0)));
    let mut found = Issue::plain(severity, d.message, target).about(d.objects).of_parts(d.parts);
    found.fix = d.fix.map(|f| Box::new(Fix { text: IssueText::Plain(f.title), command: f.command, args: f.args }));
    match d.discriminator {
        Some(by) => found.discriminated(by),
        None => found,
    }
}

impl Plugin for External {
    fn info(&self) -> Info {
        self.info.clone()
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        let desc: Description = decode(ask(&self.transport, json!({ "method": "describe" }))?)?;
        let graphics = |entry: Option<bool>| entry.unwrap_or(self.graphics);
        for c in desc.commands {
            let (t, name, g) = (self.transport.clone(), c.name.clone(), graphics(c.graphics));
            // A module that may not read the project gets none with a command that needs none.
            let sent = c.needs_project || !matches!(self.abilities, Abilities::Sandbox { read: false, .. });
            reg.command_ctx(c.name.clone(), text(c.help, &c.name), c.params, move |ctx, args| {
                let project = if sent { project_value(ctx.project(), g)? } else { Value::Null };
                let mut answer = ask(&t, json!({ "method": "command", "name": name, "params": args.0, "project": project }))?;
                if let Some(changed) = answer.get_mut("project").map(Value::take) {
                    // The project the plugin answers is the typed ops of what differs (set whole where old files repeat ids).
                    crate::host::edit_copy(ctx, |p| {
                        *p = answered_project(p, changed, g)?;
                        Ok(())
                    })?;
                }
                Ok(answer.get_mut("result").map(Value::take).unwrap_or(Value::Null))
            })
            .effect(c.effect);
            if !c.needs_project {
                reg.without_project();
            }
            if let Some(right) = &c.right {
                reg.right(right);
            }
        }
        for c in desc.checks {
            let (t, name, g) = (self.transport.clone(), c.name.clone(), graphics(c.graphics));
            let declared = declared_areas(&c.reads);
            let areas = declared.clone().unwrap_or_default();
            reg.check(c.name.clone(), text(c.title, &c.name), move |prj, an| {
                let mut request = json!({ "method": "check", "name": name, "project": project_value(prj, g)? });
                add_analysis(&mut request, &Reader::plain(prj, an), &areas);
                check_issues(ask(&t, request)?, prj.pages.len())
            })
            .scope(c.scope)
            .check_trade(&c.trade);
            if let Some(explanation) = c.explanation.filter(|e| !e.trim().is_empty()) {
                reg.explain(explanation);
            }
            if c.pages {
                let (t, name) = (self.transport.clone(), c.name.clone());
                let (areas, sandbox) = (declared.clone().unwrap_or_default(), self.abilities != Abilities::Everything);
                reg.check_pages(move |prj, an, pages| {
                    let rd = Reader::plain(prj, an);
                    // A module gets no more than it declared here either ([`wasm::narrow`]).
                    let view = sandbox.then(|| rd.view(&areas));
                    let mut request = json!({ "method": "check", "name": name, "project": project_value(view.as_ref().unwrap_or(prj), g)?, "pages": pages });
                    add_analysis(&mut request, &rd, &areas);
                    let found = check_issues(ask(&t, request)?, prj.pages.len())?;
                    // Only what lies on the pages asked about.
                    Ok(found.into_iter().filter(|i| i.target.is_some_and(|t| pages.contains(&t.0))).collect())
                });
            }
            // Declared reads: the plugin gets the project with only those areas, and the issues are kept while they stay.
            if let Some(areas) = declared {
                let (t, name, declared) = (self.transport.clone(), c.name.clone(), areas.clone());
                reg.check_reads(&areas, move |rd| {
                    let view = rd.view(&declared);
                    let mut request = json!({ "method": "check", "name": name, "project": project_value(&view, g)? });
                    let pages = view.pages.len().max(add_analysis(&mut request, rd, &declared));
                    check_issues(ask(&t, request)?, pages)
                });
                if let Some(module) = self.module.clone() {
                    let name = c.name.clone();
                    reg.check_content(move |rd| sent_key(&module, &name, rd, &areas, g));
                }
            }
        }
        for r in desc.reports {
            add_report(reg, &self.transport, r, self.graphics);
        }
        if desc.report_source {
            let (t, g) = (self.transport.clone(), self.graphics);
            reg.report_source(move |prj, _| project_reports(&t, prj, g));
        }
        for s in desc.report_steps {
            let (t, name, g) = (self.transport.clone(), s.name.clone(), self.graphics);
            // Declared reads: the plugin gets the project with only those areas, and the table is kept while they stay.
            if let Some(areas) = declared_areas(&s.reads) {
                let declared = areas.clone();
                reg.report_step_reads(s.name.clone(), text(s.title, &s.name), &areas, move |rd, table| {
                    let view = rd.view(&declared);
                    ask_step(&t, &name, &table, (&view, g), Some((rd, &declared[..])))
                });
            } else {
                reg.report_step(s.name.clone(), text(s.title, &s.name), move |prj, _, table| ask_step(&t, &name, &table, (prj, g), None));
            }
        }
        for e in desc.exporters {
            let (t, name, g) = (self.transport.clone(), e.name.clone(), graphics(e.graphics));
            reg.exporter_with(e.name.clone(), text(e.title, &e.name), e.extension, false, e.params, move |prj, _, args| {
                let answer = ask(&t, json!({ "method": "export", "name": name, "params": args.0, "project": project_value(prj, g)? }))?;
                let content = answer.get("content").and_then(Value::as_str).map(|s| Export::Text(s.to_string())).ok_or_else(|| tr_fmt!("Invalid answer of the plugin: {}", "content"))?;
                let changed = match answer.get("changed") {
                    None | Some(Value::Null) => Vec::new(),
                    Some(v) => serde_json::from_value(v.clone()).map_err(|_| tr_fmt!("Invalid answer of the plugin: {}", "changed"))?,
                };
                let left_out = match answer.get("left_out") {
                    None | Some(Value::Null) => Vec::new(),
                    Some(v) => serde_json::from_value(v.clone()).map_err(|_| tr_fmt!("Invalid answer of the plugin: {}", "left_out"))?,
                };
                Ok(Exported { content, changed, left_out })
            });
            if let Some(charset) = e.accepts {
                reg.accepts(charset);
            }
            if e.own_languages {
                reg.own_languages();
            }
        }
        for i in desc.importers {
            let (t, name) = (self.transport.clone(), i.name.clone());
            let extensions: Vec<&str> = i.extensions.iter().map(String::as_str).collect();
            reg.importer_with(i.name.clone(), text(i.title, &i.name), &extensions, i.params, move |bytes, args| {
                #[derive(Deserialize)]
                struct Answer {
                    project: Value,
                    #[serde(default)]
                    left_out: Vec<String>,
                }
                let data = openecraft_core::document::base64_encode(bytes);
                let a: Answer = decode(ask(&t, json!({ "method": "import", "name": name, "params": args.0, "data": data }))?)?;
                let mut left_out = a.left_out;
                let project = readable_project(a.project, &mut left_out)?;
                Ok(Imported { project, left_out })
            });
            if i.notes {
                let (t, name) = (self.transport.clone(), i.name.clone());
                reg.notes(move |bytes| {
                    #[derive(Deserialize)]
                    struct Answer {
                        #[serde(default)]
                        notes: Vec<String>,
                    }
                    let data = openecraft_core::document::base64_encode(bytes);
                    let a: Answer = decode(ask(&t, json!({ "method": "import_notes", "name": name, "data": data }))?)?;
                    Ok(a.notes)
                });
            }
        }
        for m in desc.mergers {
            let (t, name) = (self.transport.clone(), m.name.clone());
            let extensions: Vec<&str> = m.extensions.iter().map(String::as_str).collect();
            reg.merger(m.name.clone(), text(m.title, &m.name), &extensions, m.params, move |bytes, args| {
                let data = openecraft_core::document::base64_encode(bytes);
                decode(ask(&t, json!({ "method": "merge", "name": name, "params": args.0, "data": data }))?)
            });
        }
        for s in desc.letter_schemes {
            reg.letter_scheme(s);
        }
        for s in desc.numbering_schemes {
            reg.numbering_scheme(s);
        }
        for v in desc.views {
            openecraft_view::check(&v)?;
            reg.view(v);
        }
        for m in desc.device_models {
            reg.device_model(m.model()?);
        }
        for e in desc.events {
            let (e, of, interval, edits) = match e {
                EventDesc::Name(e) => (e, crate::Subscription::default(), None, false),
                EventDesc::Of { event, areas, kinds, objects, interval, edits, own } => (event, crate::Subscription { areas, kinds, objects, own }, interval, edits),
            };
            if e != "changed" {
                return Err(tr_fmt!("Plugin {}: unknown event {}", self.info.id, e));
            }
            let changes = openecraft_core::changes::ObjectChange::ALL.map(|c| c.name());
            let unknown = of.kinds.iter().find(|k| !changes.contains(&k.as_str())).or_else(|| of.objects.iter().find(|k| !openecraft_core::changes::OBJECT_KINDS.contains(&k.as_str())));
            if let Some(name) = unknown {
                return Err(tr_fmt!("Plugin {}: unknown kind of change or object {}", self.info.id, name));
            }
            if edits && interval.is_some() {
                return Err(tr_fmt!("Plugin {}: an event with an interval cannot edit", self.info.id));
            }
            let t = self.transport.clone();
            // The ids of what changed, not the project: an event comes with every change.
            match interval {
                Some(secs) => {
                    let outbox = Outbox::new(t, Duration::from_secs_f64(secs.clamp(1.0, 3600.0)));
                    reg.on_change_of(e, of, move |_, ev| outbox.push(ev));
                }
                None => {
                    reg.on_change_edit(e, of, move |_, ev| {
                        let mut request = event_value(ev);
                        request["method"] = "event".into();
                        let mut answer = ask(&t, request)?;
                        match answer.get_mut("commands").filter(|_| edits).map(Value::take) {
                            None | Some(Value::Null) => Ok(Vec::new()),
                            Some(Value::Array(steps)) => Ok(steps),
                            Some(_) => Err(tr_fmt!("Invalid answer of the plugin: {}", "commands")),
                        }
                    });
                }
            }
        }
        for s in desc.symbols {
            reg.symbol(s);
        }
        for c in desc.before_removal {
            let (t, name, g) = (self.transport.clone(), c.name.clone(), c.graphics.unwrap_or(self.graphics));
            let kinds: Vec<&str> = c.kinds.iter().map(String::as_str).collect();
            reg.before_removal(c.name.clone(), text(c.title, &c.name), &kinds, move |prj, removed| {
                let answer = ask(&t, json!({ "method": "before_removal", "name": name, "removed": removed, "project": project_value(prj, g)? }))?;
                Ok(answer.get("refuse").and_then(Value::as_str).filter(|r| !r.is_empty()).map(String::from))
            });
        }
        for e in desc.property_editors {
            self.add_property_editor(reg, e);
        }
        let own: crate::builtin::records::Kinds = Arc::new(std::sync::RwLock::new(desc.record_kinds.iter().map(|k| (format!("{}.{}", self.info.id, k.name), k.kind.clone())).collect()));
        for o in desc.operations {
            self.add_operation(reg, o, &own);
        }
        for k in desc.record_kinds {
            reg.record_kind(k.name, k.kind);
        }
        for p in desc.panes {
            let (t, name, g) = (self.transport.clone(), p.name.clone(), self.graphics);
            reg.pane(p.name.clone(), text(p.title, &p.name), Text::Owned(p.help), move |prj| {
                report_table(ask(&t, json!({ "method": "pane", "name": name, "project": project_value(prj, g)? }))?, prj.pages.len())
            });
        }
        for b in desc.ribbon {
            let title = text(b.title, &b.command);
            reg.ribbon_button(b.command, title, Text::Owned(b.group));
        }
        for p in desc.prompts {
            let (t, name, g) = (self.transport.clone(), p.name.clone(), graphics(p.graphics));
            reg.prompt(p.name.clone(), text(p.title, &p.name), text(p.help, &p.name), p.params, move |prj, args| {
                let answer = ask(&t, json!({ "method": "prompt", "name": name, "params": args.0, "project": project_value(prj, g)? }))?;
                answer.get("text").and_then(Value::as_str).map(str::to_string).ok_or_else(|| tr_fmt!("Invalid answer of the plugin: {}", "text"))
            });
        }
        for e in desc.gallery {
            reg.gallery_property(e)?;
        }
        for d in desc.translators {
            let (t, name) = (self.transport.clone(), d.name.clone());
            reg.translator(d.name.clone(), text(d.title, &d.name), Text::Owned(d.help), move |lines, source, target| {
                #[derive(Deserialize)]
                struct Answer {
                    translations: Vec<Option<String>>,
                }
                let a: Answer = decode(ask(&t, json!({ "method": "translate", "name": name, "lines": lines, "source": source, "target": target }))?)?;
                Ok(a.translations)
            });
        }
        for g in desc.plc_gateways {
            reg.plc_backend(gateway::backend(&self.dir, g, self.unchanged.clone())?);
        }
        if self.abilities != Abilities::Everything {
            wasm::narrow(reg);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
