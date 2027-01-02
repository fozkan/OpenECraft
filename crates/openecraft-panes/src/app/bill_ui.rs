//! Bill of materials pane (F13.13): every part of the project with its quantity, as a tree of groups, with the devices
//! and the places in the panel layout that need it; quantities and position numbers are changed and parts replaced from
//! here. It also lists the parts of the project without a device, to drag onto a page or to remove.

use super::devices_pane::header;
use super::properties_ui::key_picker;
use super::remote_ui::kept;
use crate::jobs::Job;
use crate::session::Session;
use egui::collapsing_header::CollapsingState;
use egui::{Id, RichText};
use openecraft_analysis::bill::numbers::{restart_key, restart_title, Numbering, SortBy, MAX_NUMBER, MAX_STEP, RESTARTS};
use openecraft_analysis::bill::places::{At, Place};
use openecraft_analysis::bill::{amount, nested, without_device, GroupBy, Line, Use};
use openecraft_api::Plugins;
use openecraft_core::analysis::Analysis;
use openecraft_core::collab::ReadOnly;
use openecraft_core::model::Project;
use openecraft_core::panel;
use openecraft_core::parts::{self, PartsDb};
use openecraft_core::properties::ObjectClass;
use openecraft_i18n::{lang, tr, tr_fmt, with_lang, Lang};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::part_editor::drag_row;
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Sort, Table, TableRow};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

/// So many names of devices are written out; the others are counted.
const NAMES: usize = 12;

/// The state of the pane in each project window.
#[derive(Default)]
pub struct BillUi {
    projects: HashMap<u32, Bill>,
}

impl BillUi {
    /// Drops the state of a window that was closed or shows another project now.
    pub fn forget_project(&mut self, project: u32) {
        self.projects.remove(&project);
    }

    /// Whether the rows of the window `project` were made once.
    pub fn ready(&self, project: u32) -> bool {
        self.projects.get(&project).is_some_and(|b| b.of.is_some())
    }
}

/// What the rows were made of: the state of the project, its analysis, the grouping and the language.
type Of = (u64, u64, Vec<GroupBy>, Lang);

/// The lines of the bill, their groups and the parts of the project without a device.
struct Made {
    rows: Vec<Row>,
    nodes: Vec<Node>,
    /// The levels of the grouping as the title of their column.
    title: String,
    spare: Vec<Row>,
}

/// A group of the tree. They come as they are shown, each before the groups in it.
struct Node {
    /// Open or folded is kept under it.
    id: Id,
    depth: usize,
    /// The group around it.
    above: Option<usize>,
    title: String,
    /// The title with the number of its rows the filter keeps, indented for the width of its column.
    label: String,
}

/// The key of the table: the grouping, and whether it has the column of the position numbers.
type TableKey = (&'static str, Option<usize>, bool);

/// The bill of one project.
#[derive(Default)]
struct Bill {
    /// The levels of the grouping, the outermost first; none: not grouped.
    by: Vec<GroupBy>,
    filter: String,
    rows: Vec<Row>,
    nodes: Vec<Node>,
    title: String,
    /// The parts without a device, and whether they are shown instead of the bill.
    spare: Vec<Row>,
    unplaced: bool,
    /// What `rows` are grouped by, until those of `by` are made.
    grouped: Vec<GroupBy>,
    /// Whether a row has a position number.
    numbered: bool,
    /// How the menu *Position numbers* gives them, and whether it gives those anew that are there.
    numbering: Numbering,
    anew: bool,
    of: Option<Of>,
    job: Option<(Of, Job<Made>)>,
    failed: Option<String>,
    /// The rows shown as they are sorted, and what this was made of.
    order: Vec<usize>,
    order_of: Option<(Option<Of>, String, Option<Sort>, bool)>,
    /// The lines of the table: the rows of `order` in the open groups; from the number of the rows on, the groups.
    lines: Vec<usize>,
    /// `order` or what is folded changed since the lines were made.
    stale: bool,
    /// The line whose devices are shown: title of the group and part.
    selected: Option<(String, String)>,
    /// The quantity being dragged: device, id of the part reference and value.
    dragged: Option<(String, u64, u32)>,
}

/// A line with the texts of its cells that are put together.
struct Row {
    /// The place of its group among the nodes.
    at: usize,
    /// The titles of its group and those around it.
    group: String,
    position: String,
    quantity: String,
    devices: String,
    line: Line,
}

#[derive(Clone, Copy, PartialEq)]
enum Col {
    Group,
    Position,
    Quantity,
    Unit,
    Part,
    Type,
    Manufacturer,
    Description,
    Devices,
}

impl Col {
    /// The columns of the parts without a device.
    const SPARE: [Col; 4] = [Col::Part, Col::Type, Col::Manufacturer, Col::Description];

    /// The columns while the lines are grouped by `by`; that of the positions once there are numbers.
    fn of(by: &[GroupBy], numbered: bool) -> Vec<Col> {
        let all = [Col::Group, Col::Position, Col::Quantity, Col::Unit, Col::Part, Col::Type, Col::Manufacturer, Col::Description, Col::Devices];
        let left_out = |c: &Col| *c == Col::Group && by.is_empty() || *c == Col::Position && !numbered || *c == Col::Manufacturer && by.contains(&GroupBy::Manufacturer);
        all.into_iter().filter(|c| !left_out(c)).collect()
    }

    fn column(self, group: &str) -> Column {
        match self {
            Col::Group => Column::new("group", group).min(110.0),
            Col::Position => Column::new("position", tr("Pos")).min(40.0),
            Col::Quantity => Column::new("quantity", tr("Quantity")).min(60.0),
            Col::Unit => Column::new("unit", tr("Unit")).min(40.0),
            Col::Part => Column::new("part", tr("Part number")).min(110.0),
            Col::Type => Column::new("type", tr("Type number")),
            Col::Manufacturer => Column::new("manufacturer", tr("Manufacturer")),
            Col::Description => Column::new("description", tr("Description")).min(110.0),
            Col::Devices => Column::new("devices", tr("Devices")),
        }
    }
}

impl Row {
    fn text(&self, col: Col) -> &str {
        match col {
            // Its group is the line above.
            Col::Group => "",
            Col::Position => &self.position,
            Col::Quantity => &self.quantity,
            Col::Unit => &self.line.unit,
            Col::Part => &self.line.part,
            Col::Type => &self.line.type_number,
            Col::Manufacturer => &self.line.manufacturer,
            Col::Description => &self.line.description,
            Col::Devices => &self.devices,
        }
    }
}

/// The names one after the other, no more than [`NAMES`].
fn listed<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let mut names: Vec<&str> = names.collect();
    names.dedup();
    let more = names.len().saturating_sub(NAMES);
    names.truncate(NAMES);
    let text = names.join(", ");
    if more > 0 { format!("{text}, … (+{more})") } else { text }
}

/// `root`: what the ids of the groups are made from.
fn made(prj: &Project, an: &Analysis, by: &[GroupBy], root: Id) -> Made {
    let groups = nested(prj, an, by);
    let spare = without_device(prj, &groups).into_iter().map(|line| Row { at: 0, group: String::new(), position: String::new(), quantity: String::new(), devices: String::new(), line }).collect();
    let mut rows = Vec::new();
    let mut nodes: Vec<Node> = Vec::new();
    // The values of the group before, each with its node.
    let mut path: Vec<(String, usize)> = Vec::new();
    for g in groups {
        path.truncate(path.iter().zip(&g.path).take_while(|(before, value)| before.0 == **value).count());
        for value in &g.path[path.len()..] {
            let above = path.last().map(|p| p.1);
            let id = above.map_or(root, |n| nodes[n].id).with(value);
            let title = if value.is_empty() { tr("No value").to_string() } else { value.clone() };
            nodes.push(Node { id, depth: path.len(), above, title, label: String::new() });
            path.push((value.clone(), nodes.len() - 1));
        }
        let at = path.last().map_or(0, |p| p.1);
        let group = path.iter().map(|p| nodes[p.1].title.as_str()).collect::<Vec<_>>().join(" › ");
        rows.extend(g.lines.into_iter().map(|line| Row {
            at,
            group: group.clone(),
            position: line.position.map(|n| n.to_string()).unwrap_or_default(),
            quantity: line.quantity_text(),
            devices: listed(line.uses.iter().map(|u| u.tag.as_str()).chain(line.others.iter().map(String::as_str))),
            line,
        }));
    }
    Made { rows, nodes, title: by.iter().map(|b| b.title(prj)).collect::<Vec<_>>().join(" › "), spare }
}

/// Whether a group is open, as it is at first.
fn is_open(ctx: &egui::Context, id: Id) -> bool {
    CollapsingState::load_with_default_open(ctx, id, true).is_open()
}

/// Where the grouping chosen last is kept for the user, as the widths of the columns are.
fn grouping_id() -> Id {
    Id::unique("bill_grouping")
}

impl Bill {
    /// Takes the rows that are ready, and has new ones made beside the window when they are not of the project as it is
    /// now: one job at a time, not while the mouse is down or the project is ahead of its analysis. Until then the
    /// earlier rows stay. Answers whether the rows are those of now.
    fn refresh(&mut self, ctx: &egui::Context, session: &Session, project: u32) -> bool {
        let done = self.job.as_ref().and_then(|(of, job)| Some((of.clone(), job.take()?)));
        if let Some((of, made)) = done {
            self.job = None;
            match made {
                Ok(Made { rows, nodes, title, spare }) => {
                    self.numbered = rows.iter().any(|r| r.line.position.is_some());
                    (self.rows, self.nodes, self.title, self.spare) = (rows, nodes, title, spare);
                    (self.grouped, self.failed) = (of.2.clone(), None);
                }
                Err(e) => self.failed = Some(e),
            }
            self.of = Some(of);
        }
        let an = &session.analysis;
        let of = (session.prj.generation(), an.id, self.by.clone(), lang());
        if self.of.as_ref() == Some(&of) {
            return true;
        }
        let settled = an.id != 0 && session.analysis_current() && !an.behind && !session.has_open_ops();
        if self.job.is_none() && settled && !ctx.input(|i| i.pointer.any_down()) {
            let (prj, an) = (Project::clone(&session.prj), an.copy());
            let (by, lang) = (self.by.clone(), of.3);
            let root = Id::unique(("bill_group", project, by.iter().map(GroupBy::key).collect::<Vec<_>>()));
            let work = move || with_lang(lang, || made(&prj, &an, &by, root));
            self.job = Some((of, Job::start(tr("Bill of materials").to_string(), ctx, work)));
        }
        false
    }

    /// Filters and sorts the rows anew when they, the filter or the sorting changed. The groups stay together.
    fn sort_rows(&mut self, cols: &[Col], sort: Option<Sort>) {
        let of = (self.of.clone(), self.filter.clone(), sort, self.unplaced);
        if self.order_of.as_ref() == Some(&of) {
            return;
        }
        let rows = self.shown();
        let mut order: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].line.matches(&self.filter)).collect();
        if let Some((sort, col)) = sort.and_then(|s| Some((s, *cols.get(s.column)?))) {
            // A stable sort: lines with the same value stay in the order of the bill.
            order.sort_by(|&a, &b| match col {
                Col::Group if sort.descending => rows[b].at.cmp(&rows[a].at),
                Col::Group => rows[a].at.cmp(&rows[b].at),
                _ => rows[a].at.cmp(&rows[b].at).then_with(|| sort.compare(rows[a].text(col), rows[b].text(col))),
            });
        }
        (self.order, self.order_of, self.stale) = (order, Some(of), true);
        if !self.in_groups() {
            return;
        }
        let mut counts = vec![0; self.nodes.len()];
        for &i in &self.order {
            self.around(self.rows[i].at).for_each(|n| counts[n] += 1);
        }
        for (n, count) in self.nodes.iter_mut().zip(counts) {
            n.label = format!("{}{} ({count})", "     ".repeat(n.depth + 1), n.title);
        }
    }

    /// Whether the table is a tree now.
    fn in_groups(&self) -> bool {
        !self.unplaced && !self.nodes.is_empty()
    }

    /// The group `node` and those around it, the innermost first.
    fn around(&self, node: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(node), move |&n| self.nodes[n].above)
    }

    /// The lines of the table: each group before its first row, without what is in a folded one.
    fn tree(&self, ctx: &egui::Context) -> Vec<usize> {
        if !self.in_groups() {
            return self.order.clone();
        }
        // Whether the rows of a group show.
        let mut open: Vec<bool> = Vec::with_capacity(self.nodes.len());
        for n in &self.nodes {
            let shown = n.above.is_none_or(|above| open[above]);
            open.push(shown && is_open(ctx, n.id));
        }
        let (mut out, mut begun) = (Vec::new(), vec![false; self.nodes.len()]);
        for &i in &self.order {
            let at = self.rows[i].at;
            let new: Vec<usize> = self.around(at).take_while(|&n| !begun[n]).collect();
            for n in new.into_iter().rev() {
                begun[n] = true;
                if self.nodes[n].above.is_none_or(|above| open[above]) {
                    out.push(self.rows.len() + n);
                }
            }
            if open[at] {
                out.push(i);
            }
        }
        out
    }

    /// A group was opened or folded; `all`: the groups in this one are to open too.
    fn refold(&mut self, ctx: &egui::Context, all: Option<Id>) {
        self.stale = true;
        ctx.request_repaint();
        let Some(at) = all.and_then(|id| self.nodes.iter().position(|n| n.id == id)) else { return };
        let depth = self.nodes[at].depth;
        for n in self.nodes[at + 1..].iter().take_while(|n| n.depth > depth) {
            let mut state = CollapsingState::load_with_default_open(ctx, n.id, true);
            state.set_open(true);
            state.store(ctx);
        }
    }

    /// The columns of what is shown and the key of its table, with the rows filtered and sorted for it.
    fn arrange(&mut self, ui: &egui::Ui) -> (Vec<Col>, Vec<Column>, TableKey) {
        let cols = if self.unplaced { Col::SPARE.to_vec() } else { Col::of(&self.grouped, self.numbered) };
        let columns: Vec<Column> = cols.iter().map(|c| c.column(&self.title)).collect();
        // One set of widths for all groupings that are no quick pick.
        let by = match self.grouped.as_slice() {
            [] => 0,
            [one] => GroupBy::ALL.iter().position(|b| b == one).unwrap_or(GroupBy::ALL.len()),
            _ => GroupBy::ALL.len(),
        };
        let by = (!self.unplaced).then_some(by);
        let key = ("bill", by, self.numbered && !self.unplaced);
        self.sort_rows(&cols, Table::new(ui, key, &columns).sort());
        if std::mem::take(&mut self.stale) {
            self.lines = self.tree(ui.ctx());
        }
        (cols, columns, key)
    }

    /// The rows [`Bill::order`] is of.
    fn shown(&self) -> &[Row] {
        if self.unplaced { &self.spare } else { &self.rows }
    }

    /// The text of a line of the table in a column.
    fn text(&self, line: usize, col: Col) -> &str {
        match self.shown().get(line) {
            Some(row) => row.text(col),
            None if col == Col::Group => &self.nodes[line - self.shown().len()].label,
            None => "",
        }
    }

    /// The selected line among those shown; grouped otherwise, the first of its part. A part without a device has nothing
    /// to show below the table.
    fn selected(&self) -> Option<usize> {
        if self.unplaced {
            return None;
        }
        let (group, part) = self.selected.as_ref()?;
        let find = |ok: &dyn Fn(&Row) -> bool| self.order.iter().copied().find(|&i| ok(&self.rows[i]));
        find(&|r| r.line.part == *part && r.group == *group).or_else(|| find(&|r| r.line.part == *part))
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct BillOut {
    /// Show the device on its page or in the panel layout.
    pub show: Option<String>,
    /// Open the part selection for the device, to replace the part.
    pub replace: Option<(String, String)>,
    /// Show the place in the panel layout, or the cable on its page.
    pub show_place: Option<At>,
    /// Open the part selection for the place, to replace the part.
    pub replace_place: Option<(Place, String)>,
    /// Show the part of the project in the parts management.
    pub manage: Option<String>,
    /// Run this export: the table to edit.
    pub export: Option<&'static str>,
    /// Ask for the edited table, to show what it would change.
    pub import: bool,
    pub error: Option<String>,
}

/// What may be changed from the pane.
struct Can<'a> {
    /// Why no quantity may be changed, no part replaced.
    quantity: Option<String>,
    replace: Option<String>,
    /// The same of a part in the panel layout and of that of a cable.
    layout: Option<String>,
    cable: Option<String>,
    /// Why no part may be removed from the project.
    remove: Option<String>,
    /// The same of the position numbers.
    number: Option<String>,
    /// Why no part may be placed.
    place: Option<String>,
    /// Why the table to edit cannot be written, or not read back.
    export: Option<String>,
    import: Option<String>,
    sections: &'a [Arc<ReadOnly>],
}

impl<'a> Can<'a> {
    fn new(plugins: &Plugins, view_only: bool, sections: &'a [Arc<ReadOnly>]) -> Can<'a> {
        let why = |name: &str| match plugins.command(name) {
            _ if view_only => Some(tr("Read only").to_string()),
            None if name == "place_part" => None,
            None => Some(tr("The plugin Devices is switched off").to_string()),
            Some(c) => plugins.missing_right(c).map(openecraft_core::collab::needs),
        };
        let other = |name: &str| match plugins.command(name) {
            None if !view_only => Some(tr("The plugin of this command is switched off").to_string()),
            _ => why(name),
        };
        let remove = why("delete_project_part").or_else(|| kept(sections, |l| l.parts()).map(str::to_string));
        let export = plugins.exporter("bill_quantities_csv").is_none().then(|| tr("The plugin Devices is switched off").to_string());
        Can { quantity: why("set_device_part_quantity"), replace: why("replace_device_part"), layout: other("set_panel_item"), cable: other("apply_cable_part"), remove, number: why("set_bill_position"), place: why("place_part"), export, import: why("import_bill_quantities"), sections }
    }

    fn device(&self, tag: &str) -> Option<&str> {
        kept(self.sections, |l| l.device(tag))
    }

    /// Why the part of the place may not be replaced.
    fn at(&self, p: &Place) -> Option<&str> {
        if p.command().is_none() {
            return Some(p.why_counted());
        }
        if let At::Cable(_) = p.at {
            return self.cable.as_deref().or_else(|| kept(self.sections, |l| l.cable_part(&p.owner)));
        }
        let owner = || if p.device.is_empty() { None } else { self.device(&p.device) };
        self.layout.as_deref().or_else(|| kept(self.sections, |l| l.layout())).or_else(owner)
    }
}

/// Sets the quantity of the part reference `id` of the device `tag` by the command `set_device_part_quantity`, as one
/// undo step. The place the command takes is looked up now: it may have moved since the rows were made.
pub fn set_quantity(session: &mut Session, plugins: &Plugins, tag: &str, id: u64, count: u32) -> Result<(), String> {
    let place = session.prj.devices.get(tag).and_then(|d| d.parts.iter().position(|p| p.id == id));
    let index = place.ok_or_else(|| tr_fmt!("No part reference {} on device {}", id, tag))? + 1;
    super::plugins_ui::run_named(session, plugins, "set_device_part_quantity", json!({ "tag": tag, "index": index, "count": count })).map(|_| ())
}

/// The arguments of the command of `at` ([`At::command`]) that give it the part `number`. Commands find an enclosure or a
/// cable by its name: one that is not the only one of it is refused.
fn place_args(prj: &Project, at: At, number: &str) -> Result<Value, String> {
    let gone = || tr("This place is no longer in the project").to_string();
    let twice = |name: &str| tr_fmt!("Several are called {}: give each a name of its own first", name);
    let (At::Enclosure(id) | At::Plane(id, _) | At::Item(id, _) | At::Cable(id)) = at;
    if let At::Cable(_) = at {
        let c = prj.cables.iter().find(|c| c.id == id).ok_or_else(gone)?;
        if prj.cables.iter().filter(|o| o.tag == c.tag).count() > 1 {
            return Err(twice(&c.tag));
        }
        return Ok(json!({ "cable": c.tag, "part": number }));
    }
    let e = prj.layout.enclosures.iter().find(|e| e.id == id).ok_or_else(gone)?;
    if prj.layout.enclosures.iter().filter(|o| o.name == e.name).count() > 1 {
        return Err(twice(&e.name));
    }
    let mut args = json!({ "enclosure": e.name, "part": number });
    match at {
        At::Item(_, item) => args["id"] = e.item(item).ok_or_else(gone)?.id.into(),
        At::Plane(_, plane) => {
            let name = &panel::plane(e, plane).ok_or_else(gone)?.name;
            if panel::find_plane(e, name) != Some(plane) {
                return Err(twice(name));
            }
            args["plane"] = name.as_str().into();
        }
        _ if panel::body_follows(e, number) => {
            return Err(tr_fmt!("The body of {} follows from its system and size: choose the part of a maker, or change them in the panel layout", e.name));
        }
        _ => {}
    }
    Ok(args)
}

/// Gives the place `at` the part `number` by its command, as one undo step; a part the project lacks is saved in it
/// before, with the parts that come with it (`parts::ensure_in_project`).
pub fn replace_at(session: &mut Session, plugins: &Plugins, db: &PartsDb, at: At, number: &str) -> Result<(), String> {
    let args = place_args(&session.prj, at, number)?;
    let command = |name: &str| plugins.command(name).cloned().ok_or_else(|| tr("The plugin of this command is switched off").to_string());
    let mut with = Project::clone(&session.prj);
    parts::ensure_in_project(&mut with, db, number);
    let mut batch: openecraft_api::Batch = Vec::new();
    for part in with.parts.iter().filter(|p| !session.prj.parts.iter().any(|own| own.number == p.number)) {
        let args = json!({ "part": serde_json::to_value(part).map_err(|e| e.to_string())? });
        batch.push((command("save_project_part")?, args.as_object().cloned().unwrap_or_default()));
    }
    batch.push((command(at.command())?, args.as_object().cloned().unwrap_or_default()));
    session.run_batch(plugins, &batch, openecraft_core::engine::Origin::Editor).map(|_| ())
}

/// What a field of the devices below the table changed.
enum Change {
    /// Device, id of the part reference and its quantity.
    Quantity(String, u64, u32),
    /// Part and its position number.
    Position(String, Option<u32>),
}

/// Draws the bill of the project in the window `project`. `sections`: the working sections that keep devices.
pub fn bill_pane(session: &mut Session, plugins: &Plugins, st: &mut BillUi, project: u32, view_only: bool, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> BillOut {
    let st = st.projects.entry(project).or_insert_with(|| {
        let keys = ui.data_mut(|d| d.get_persisted::<Vec<String>>(grouping_id())).unwrap_or_default();
        Bill { by: keys.iter().filter_map(|key| GroupBy::from_key(&session.prj, key)).collect(), ..Default::default() }
    });
    // A property of the user may be gone.
    st.by.retain(|by| *by != GroupBy::None && GroupBy::from_key(&session.prj, &by.key()).is_some());
    let mut out = BillOut::default();
    if grouping(ui, &mut st.by, &session.prj) {
        let keys: Vec<String> = st.by.iter().map(GroupBy::key).collect();
        ui.data_mut(|d| d.insert_persisted(grouping_id(), keys));
    }
    let current = st.refresh(ui.ctx(), session, project);
    st.arrange(ui);
    let can = Can::new(plugins, view_only, sections);
    if let Some((command, args)) = toolbar(ui, st, current, &can, &mut out) {
        out.error = super::plugins_ui::run_named(session, plugins, command, args).err();
    }
    // The toolbar may have changed what is shown.
    let (cols, columns, key) = st.arrange(ui);
    if let Some(e) = &st.failed {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    if st.order.is_empty() {
        if st.of.is_some() {
            ui.weak(if st.shown().is_empty() { tr("Nothing to show.") } else { tr("No part matches.") });
        }
        return out;
    }
    let selected = st.selected();
    let mut done = None;
    if let Some(i) = selected {
        let (row, numbered, dragged) = (&st.rows[i], st.numbered, &mut st.dragged);
        egui::Panel::bottom("bill_devices").resizable(true).default_size(220.0).min_size(90.0).show(ui, |ui| done = details(ui, row, numbered, dragged, &can, &mut out));
    }
    // Let go where the field was not drawn: not taken over later.
    if ui.ctx().dragged_id().is_none() {
        st.dragged = None;
    }
    let table = Table::new(ui, key, &columns);
    match lines(ui, st, table, &cols, selected, &can, &mut out) {
        Some(Hit::Row(i)) if !st.unplaced => st.selected = Some((st.rows[i].group.clone(), st.rows[i].line.part.clone())),
        Some(Hit::Fold(all)) => st.refold(ui.ctx(), all),
        Some(Hit::Remove(part)) => out.error = super::plugins_ui::run_named(session, plugins, "delete_project_part", json!({ "part": part })).err(),
        _ => {}
    }
    // The field shows what was set until the new rows are there.
    let set = match done {
        Some(Change::Quantity(tag, id, count)) => set_quantity(session, plugins, &tag, id, count).map(|()| {
            st.rows.iter_mut().flat_map(|r| &mut r.line.uses).filter(|u| u.id == id && u.tag == tag).for_each(|u| u.count = count);
        }),
        Some(Change::Position(part, number)) => super::plugins_ui::run_named(session, plugins, "set_bill_position", json!({ "part": part, "number": number })).map(|_| {
            st.rows.iter_mut().filter(|r| r.line.part == part).for_each(|r| r.line.position = number);
        }),
        None => Ok(()),
    };
    out.error = set.err().or(out.error);
    out
}

/// The grouping, the filter, the menu of the position numbers and the table to edit; the command it asks for with its
/// arguments.
fn toolbar(ui: &mut egui::Ui, st: &mut Bill, current: bool, can: &Can<'_>, out: &mut BillOut) -> Option<(&'static str, Value)> {
    let mut asked = None;
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text(tr("Filter")).desired_width(160.0));
            let button = egui::Button::new(tr("Position numbers"));
            let r = ui.add_enabled(can.number.is_none() && !st.rows.is_empty(), button).on_disabled_hover_text(can.number.as_deref().unwrap_or(tr("Nothing to show.")));
            egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| asked = numbering_menu(ui, st));
            let text = tr_fmt!("Parts without a device ({})", st.spare.len());
            ui.add_enabled_ui(st.unplaced || !st.spare.is_empty(), |ui| _ = ui.toggle_value(&mut st.unplaced, text));
            let hint = tr("The quantity of every device as a table to edit in a spreadsheet and import again");
            for (text, name) in [(tr("Export CSV…"), "bill_quantities_csv"), (tr("Export Excel…"), "bill_quantities_xlsx")] {
                let r = ui.add_enabled(can.export.is_none() && !st.rows.is_empty(), egui::Button::new(text));
                if r.on_hover_text(hint).on_disabled_hover_text(can.export.as_deref().unwrap_or(tr("Nothing to show."))).clicked() {
                    out.export = Some(name);
                }
            }
            let r = ui.add_enabled(can.import.is_none(), egui::Button::new(tr("Import CSV / Excel…")));
            let hint = tr("Reads the edited table and shows what it would change");
            out.import |= r.on_hover_text(hint).on_disabled_hover_text(can.import.as_deref().unwrap_or_default()).clicked();
            ui.weak(tr_fmt!("{} of {} rows", st.order.len(), st.shown().len()));
            if !current {
                ui.spinner();
            }
        });
    });
    asked
}

/// The levels of the grouping: one of the usual ones at each, or a property; whether they were changed.
fn grouping(ui: &mut egui::Ui, by: &mut Vec<GroupBy>, prj: &Project) -> bool {
    let before = by.clone();
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Group by"));
            for n in 0..=before.len() {
                let now = before.get(n).unwrap_or(&GroupBy::None);
                let text = if n > 0 && *now == GroupBy::None { tr("Then by…").to_string() } else { now.title(prj) };
                egui::ComboBox::from_id_salt(("bill_by", n)).selected_text(text).show_ui(ui, |ui| {
                    for pick in GroupBy::ALL.into_iter().filter(|p| p == now || !before.contains(p)) {
                        let title = if n > 0 && pick == GroupBy::None { tr("Remove").to_string() } else { pick.title(prj) };
                        // There is nothing to remove yet.
                        if n > 0 && n == before.len() && pick == GroupBy::None || !ui.selectable_label(pick == *now, title).clicked() {
                            continue;
                        }
                        match before.len() > n {
                            true if pick == GroupBy::None => _ = by.remove(n),
                            true => by[n] = pick,
                            false if pick != GroupBy::None => by.push(pick),
                            false => {}
                        }
                    }
                });
            }
            let property = key_picker(ui, prj, &[ObjectClass::Device, ObjectClass::Part], false, tr("➕ Property")).map(GroupBy::Property);
            by.extend(property.filter(|p| !before.contains(p)));
        });
    });
    *by != before
}

/// The menu that gives the parts position numbers or takes them away.
fn numbering_menu(ui: &mut egui::Ui, st: &mut Bill) -> Option<(&'static str, Value)> {
    let mut asked = None;
    if st.numbered {
        let mut keep = !st.anew;
        if ui.checkbox(&mut keep, tr("Keep the numbers given")).changed() {
            st.anew = !keep;
        }
    }
    let only_missing = st.numbered && !st.anew;
    let how = &mut st.numbering;
    egui::Grid::new("bill_numbering").num_columns(2).show(ui, |ui| {
        ui.label(tr("Start"));
        ui.add(egui::DragValue::new(&mut how.start).range(1..=MAX_NUMBER).clamp_existing_to_range(false));
        ui.end_row();
        ui.label(tr("Step"));
        ui.add(egui::DragValue::new(&mut how.step).range(1..=MAX_STEP).clamp_existing_to_range(false));
        ui.end_row();
        ui.label(tr("Sort by"));
        ui.vertical(|ui| SortBy::ALL.into_iter().for_each(|s| _ = ui.radio_value(&mut how.sort, s, s.title())));
        ui.end_row();
        // The numbers that stay begin again where they did.
        if !only_missing {
            ui.label(tr("Begin again"));
            ui.vertical(|ui| RESTARTS.into_iter().for_each(|r| _ = ui.radio_value(&mut how.restart, r, restart_title(r))));
            ui.end_row();
        }
    });
    if ui.button(tr("Number the parts")).clicked() {
        let mut args = json!({ "start": how.start, "step": how.step, "sort_by": how.sort.key(), "only_missing": only_missing });
        if !only_missing {
            args["restart"] = restart_key(how.restart).into();
        }
        asked = Some(("number_bill_of_materials", args));
    }
    if st.numbered && ui.button(tr("Remove the numbers")).clicked() {
        asked = Some(("remove_bill_positions", json!({})));
    }
    if asked.is_some() {
        st.anew = false;
        ui.close();
    }
    asked
}

/// What was clicked in the table.
enum Hit {
    Row(usize),
    /// The part is to be removed from the project.
    Remove(String),
    /// A group, which is open now or folded; with its id, all groups in it are to open.
    Fold(Option<Id>),
}

/// The table of the lines; what was clicked.
fn lines(ui: &mut egui::Ui, st: &Bill, mut table: Table<'_>, cols: &[Col], selected: Option<usize>, can: &Can<'_>, out: &mut BillOut) -> Option<Hit> {
    let texts = |col: usize| st.lines.iter().take(500).map(|&i| st.text(i, cols[col])).collect::<Vec<&str>>();
    if table.fit_all_requested() {
        table.fit_all_content(ui, texts);
    } else if let Some(col) = table.auto_size_column() {
        table.fit_content(ui, col, texts(col));
    }
    let mut order = st.lines.clone();
    table.hold_order(ui, &mut order);
    let mut clicked = None;
    table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
        let i = order[row.index()];
        let Some(r) = st.shown().get(i) else {
            let node = &st.nodes[i - st.shown().len()];
            for &col in cols {
                row.col(|ui| {
                    if let Some(all) = (col == Col::Group).then(|| group_cell(ui, node)).flatten() {
                        clicked = Some(Hit::Fold(all));
                    }
                });
            }
            return;
        };
        row.set_selected(selected == Some(i));
        let menu = row_menu::begin(row_ui, ("bill", &r.group, &r.line.part));
        for &col in cols {
            row.col(|ui| {
                let text = r.text(col);
                if col != Col::Part {
                    let label = ui.label(text);
                    if !text.is_empty() {
                        label.on_hover_text(text);
                    }
                    return;
                }
                if st.unplaced {
                    let r = drag_row(ui, can.place.is_none(), text, |ui| ui.selectable_label(false, text));
                    if r.chosen(tr("Show in parts management")) {
                        out.manage = Some(text.to_string());
                    }
                    if can.remove.is_none() && r.chosen(tr("Remove from the project")) {
                        clicked = Some(Hit::Remove(text.to_string()));
                    }
                    if let Some(why) = &can.place {
                        r.on_hover_text(why);
                    }
                    return;
                }
                let shown = if r.line.alike.is_empty() && r.line.same_position.is_empty() { RichText::new(text) } else { RichText::new(text).color(ui.visuals().warn_fg_color) };
                if part_cell(ui.selectable_label(selected == Some(i), shown), &r.line, can, out) {
                    clicked = Some(Hit::Row(i));
                }
            });
        }
        menu.end_at(row_ui, &[row.response().rect]);
    });
    clicked
}

/// The header of a group in its cell; `Some` when it was opened or folded, with its id to open all in it.
fn group_cell(ui: &mut egui::Ui, node: &Node) -> Option<Option<Id>> {
    let rect = ui.max_rect();
    let rect = rect.with_min_x((rect.left() + node.depth as f32 * ui.spacing().indent).min(rect.right()));
    let open = is_open(ui.ctx(), node.id);
    let (r, changed) = header(ui, rect, node.id, open, true, RichText::new(node.label.trim_start()).strong().into());
    r.on_hover_text(&node.title);
    changed
}

/// The entries of the menu of a line and what its part number tells; whether it was clicked.
fn part_cell(r: egui::Response, line: &Line, can: &Can<'_>, out: &mut BillOut) -> bool {
    let mut r = r.on_hover_text(&line.part).offered(tr("Show what needs it"));
    if !line.known {
        r = r.on_hover_text(tr("The project has no data of this part"));
    }
    if !line.alike.is_empty() {
        r = r.on_hover_text(tr_fmt!("Also written: {}", line.alike.join(", ")));
    }
    if !line.same_position.is_empty() {
        r = r.on_hover_text(tr_fmt!("The same position number: {}", line.same_position.join(", ")));
    }
    // With several devices it would not be clear which one is meant.
    if let Some(first) = line.uses.first().filter(|f| line.uses.iter().all(|u| u.tag == f.tag)) {
        if r.chosen(tr("Show")) {
            out.show = Some(first.tag.clone());
        }
        if first.index > 0 && can.replace.is_none() && can.device(&first.tag).is_none() && r.chosen(tr("Replace part…")) {
            out.replace = Some((first.tag.clone(), line.part.clone()));
        }
    }
    if let ([], [only]) = (line.uses.as_slice(), line.places.as_slice()) {
        if r.chosen(tr("Show")) {
            out.show_place = Some(only.at);
        }
        if can.at(only).is_none() && r.chosen(tr("Replace part…")) {
            out.replace_place = Some((only.clone(), line.part.clone()));
        }
    }
    r.clicked()
}

/// The devices and places of a line, what else needs its part and its position number; what was changed.
fn details(ui: &mut egui::Ui, row: &Row, numbered: bool, dragged: &mut Option<(String, u64, u32)>, can: &Can<'_>, out: &mut BillOut) -> Option<Change> {
    let l = &row.line;
    let mut done = None;
    let space = ui.available_height();
    egui::ScrollArea::vertical().id_salt("bill_about").max_height(space * 0.5).auto_shrink([false, true]).show(ui, |ui| {
        let about = [&l.part, &l.type_number, &l.manufacturer, &l.description].into_iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
        ui.add(egui::Label::new(RichText::new(about).strong()).wrap());
        if !l.known {
            ui.add(egui::Label::new(RichText::new(tr("The project has no data of this part")).weak()).wrap());
        }
        if !l.alike.is_empty() {
            let text = RichText::new(tr_fmt!("Also written: {}", l.alike.join(", "))).color(ui.visuals().warn_fg_color);
            ui.add(egui::Label::new(text).wrap());
        }
        if numbered {
            ui.horizontal(|ui| done = position(ui, l, can));
        }
        if !l.same_position.is_empty() {
            let text = RichText::new(tr_fmt!("The same position number: {}", l.same_position.join(", "))).color(ui.visuals().warn_fg_color);
            ui.add(egui::Label::new(text).wrap());
        }
        // Those with a row below are not named twice.
        let others = listed(l.others.iter().map(String::as_str).filter(|o| l.places.iter().all(|p| p.owner != *o)));
        if !others.is_empty() {
            ui.add(egui::Label::new(tr_fmt!("Also for: {}", others)).wrap());
        }
        if !l.components.is_empty() {
            let parts = l.components.iter().map(|(part, n)| format!("{} × {part}", amount(*n))).collect::<Vec<_>>().join(", ");
            ui.add(egui::Label::new(tr_fmt!("Contains: {}", parts)).wrap());
        }
    });
    if l.uses.is_empty() && l.places.is_empty() {
        return done;
    }
    let columns = [
        Column::new("device", tr("Used for")),
        Column::new("quantity", tr("Quantity")).min(70.0),
        Column::new("counted", tr("Counted")).min(60.0),
        Column::new("replace", "").fixed(32.0),
    ];
    let table = Table::new(ui, "bill_uses", &columns);
    // The devices, then the places.
    let devices = l.uses.len();
    let titles: Vec<String> = l.uses.iter().map(|u| u.tag.clone()).chain(l.places.iter().map(Place::title)).collect();
    let mut order: Vec<usize> = (0..titles.len()).collect();
    match table.sort() {
        Some(s) if s.column == 0 => order.sort_by(|&a, &b| s.compare(&titles[a], &titles[b])),
        Some(s) => {
            let value = |i: usize| match l.uses.get(i) {
                Some(u) if s.column == 1 => u.count as f32,
                Some(u) => u.quantity,
                None => l.places[i - devices].quantity,
            };
            order.sort_by(|&a, &b| if s.descending { value(b).total_cmp(&value(a)) } else { value(a).total_cmp(&value(b)) });
        }
        None => {}
    }
    table.hold_order(ui, &mut order);
    table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
        let i = order[row.index()];
        let Some(u) = l.uses.get(i) else {
            place_row(row_ui, &mut row, &l.places[i - devices], &l.part, can, out);
            return;
        };
        let menu = row_menu::begin(row_ui, ("bill use", &u.tag, u.id));
        row.col(|ui| {
            if ui.link(RichText::new(&u.tag).monospace()).on_hover_text(&u.tag).offered(tr("Show")).clicked() {
                out.show = Some(u.tag.clone());
            }
        });
        row.col(|ui| _ = ui.push_id((&u.tag, u.id), |ui| done = done.take().or(quantity(ui, u, dragged, can).map(|(tag, id, count)| Change::Quantity(tag, id, count)))));
        row.col(|ui| {
            let r = ui.label(amount(u.quantity));
            if u.index > 0 && (u.quantity - u.count as f32).abs() > 1e-3 {
                r.on_hover_text(tr("Counted once for each terminal or pin"));
            }
        });
        row.col(|ui| {
            if u.index == 0 {
                return;
            }
            let why = can.replace.as_deref().or_else(|| can.device(&u.tag)).unwrap_or_default();
            if ui.add_enabled_ui(why.is_empty(), |ui| icons::button(ui, Icon::ReplaceSymbol, tr("Replace part…"))).inner.refused(why).clicked() {
                out.replace = Some((u.tag.clone(), l.part.clone()));
            }
        });
        menu.end_at(row_ui, &[row.response().rect]);
    });
    done
}

/// The row of a place that needs the part `part`: its quantity follows from the project and is changed there.
fn place_row(row_ui: &egui::Ui, row: &mut TableRow<'_, '_>, p: &Place, part: &str, can: &Can<'_>, out: &mut BillOut) {
    let menu = row_menu::begin(row_ui, ("bill place", p.at, &p.name));
    row.col(|ui| {
        let title = p.title();
        if ui.link(RichText::new(&title).monospace()).on_hover_text(&title).offered(tr("Show")).clicked() {
            out.show_place = Some(p.at);
        }
    });
    row.col(|ui| _ = ui.label(p.quantity_text()).on_hover_text(p.why_counted()));
    row.col(|_| {});
    row.col(|ui| {
        let why = can.at(p).unwrap_or_default();
        if ui.add_enabled_ui(why.is_empty(), |ui| icons::button(ui, Icon::ReplaceSymbol, tr("Replace part…"))).inner.refused(why).clicked() {
            out.replace_place = Some((p.clone(), part.to_string()));
        }
    });
    menu.end_at(row_ui, &[row.response().rect]);
}

/// The position number of a part to change, empty when it has none; what was set, once the field is left.
fn position(ui: &mut egui::Ui, l: &Line, can: &Can<'_>) -> Option<Change> {
    ui.label(tr("Position number"));
    let given = l.position.unwrap_or_default();
    let mut n = given;
    let field = egui::DragValue::new(&mut n)
        .range(0..=MAX_NUMBER)
        .clamp_existing_to_range(false)
        .update_while_editing(false)
        // Typed only: one dragged past other numbers would take them on the way.
        .speed(0.0)
        .custom_formatter(|n, _| if n == 0.0 { "–".into() } else { format!("{n:.0}") })
        .custom_parser(|text| if matches!(text.trim(), "" | "–" | "-") { Some(0.0) } else { text.trim().parse::<f64>().ok().filter(|n| *n >= 1.0) });
    let why = can.number.as_deref().unwrap_or_default();
    ui.push_id(&l.part, |ui| ui.add_enabled(why.is_empty(), field).on_disabled_hover_text(why));
    (n != given).then(|| Change::Position(l.part.clone(), Some(n).filter(|n| *n > 0)))
}

/// The quantity of a part reference to change; what was set, once the field is left or let go.
fn quantity(ui: &mut egui::Ui, u: &Use, dragged: &mut Option<(String, u64, u32)>, can: &Can<'_>) -> Option<(String, u64, u32)> {
    if u.index == 0 {
        ui.label(amount(u.quantity)).on_hover_text(tr("Counted from the terminal strip"));
        return None;
    }
    let mut count = dragged.as_ref().filter(|d| d.0 == u.tag && d.1 == u.id).map_or(u.count, |d| d.2);
    let why = can.quantity.as_deref().or_else(|| can.device(&u.tag)).unwrap_or_default();
    let field = egui::DragValue::new(&mut count).range(1..=100_000).clamp_existing_to_range(false).update_while_editing(false);
    let r = ui.add_enabled(why.is_empty(), field).on_disabled_hover_text(why);
    if r.dragged() {
        if r.changed() {
            *dragged = Some((u.tag.clone(), u.id, count));
        }
        return None;
    }
    if !r.changed() && !r.drag_stopped() {
        return None;
    }
    *dragged = None;
    (count != u.count).then(|| (u.tag.clone(), u.id, count))
}

#[cfg(test)]
mod tests;
