//! The device list. Through the report queries it is made from the rows of the last list: only the devices an edit can have
//! changed get new ones (issue #2342).

use super::{loc_str, PART_COLUMNS};
use openecraft_core::index::{DeviceEntry, Index, Shared};
use openecraft_core::model::page_types::PageType;
use openecraft_core::model::{natural_cmp, Page, PageList, PartRef, Project, ProjectInfo, ReportKind, Section};
use openecraft_core::parts::Part;
use openecraft_core::report_queries::{Area, Reader};
use openecraft_core::structure::{FURTHER_DESIGNATIONS, TYPE_DESIGNATION};
use openecraft_core::table::Table;
use openecraft_core::tables::{self, PropColumn, TableKind, ViewUnits};
use openecraft_i18n::tr_const;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

#[cfg(test)]
thread_local! {
    /// The devices whose rows were made on this thread.
    pub(super) static MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The rows of one device.
struct DeviceRows {
    tag: String,
    rows: Vec<Vec<String>>,
    /// Where they lead: page index, symbol.
    target: (usize, u64),
    /// They show a further placement, whose texts come from its function on whichever page that is.
    placement: bool,
}

/// The last device list with all it was made from. One with property columns is not kept: a property can show anything.
pub(super) struct Kept {
    rest: Arc<Project>,
    info: ProjectInfo,
    pages: PageList,
    sections: Vec<Section>,
    page_types: Vec<PageType>,
    index: Shared<BTreeMap<String, DeviceEntry>>,
    shown: Shown,
    /// In the order of the list.
    devices: Vec<DeviceRows>,
}

/// The columns the list has only when a device has something for them.
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    /// Of [`PART_COLUMNS`].
    parts: Vec<usize>,
    typed: bool,
    further: bool,
}

/// What the rows of all devices are made with.
struct Columns<'a> {
    shown: Shown,
    /// The parts of the listed devices by number, each looked up once.
    parts: HashMap<&'a str, Option<Cow<'a, Part>>>,
    /// A column per property defined for devices, a quantity in the unit asked for.
    props: Vec<PropColumn>,
}

/// The device list; the columns of the type designations and the further reference
/// designations once a device has its own.
pub(super) fn device_list(prj: &Project, idx: &Index, units: &ViewUnits) -> Table {
    let cols = Columns::of(prj, idx, units);
    let _kept = (!cols.props.is_empty()).then(|| openecraft_core::properties::keep_device_symbols(prj));
    table(&cols, &all_rows(prj, idx, &cols))
}

/// The device list of the report queries, with the rows kept of the last one.
pub(super) fn of_reader(rd: &Reader) -> Table {
    let prj = rd.view(&[Area::PagesRead, Area::Rest, Area::Info]);
    let name = ReportKind::DeviceList.name();
    let (table, kept) = openecraft_core::frame::with_column_offsets(&prj, || following(&prj, rd.index(), rd.rest(), rd.take_kept(name)));
    if let Some(kept) = kept {
        rd.keep(name, kept);
    }
    table
}

/// The device list of `prj`, whose [`Area::Rest`] is `rest`, after the one `last` was kept of, and what to keep of it.
pub(super) fn following(prj: &Project, idx: &Index, rest: Arc<Project>, last: Option<Kept>) -> (Table, Option<Kept>) {
    let cols = Columns::of(prj, idx, &ViewUnits::new());
    if !cols.props.is_empty() {
        return (device_list(prj, idx, &ViewUnits::new()), None);
    }
    let last = last.filter(|l| l.shown == cols.shown);
    let changed = last.as_ref().and_then(|l| changed(l, prj, idx, &rest));
    let devices = match (last, changed) {
        (Some(last), Some(changed)) => {
            let mut devices = last.devices;
            devices.retain(|d| !changed.contains(&d.tag));
            devices.extend(changed.iter().filter_map(|tag| rows(prj, tag, idx.devices.get(tag)?, &cols)));
            // The kept ones are in order, so this only puts the new ones among them.
            devices.sort_by(|a, b| natural_cmp(&a.tag, &b.tag).then_with(|| a.tag.cmp(&b.tag)));
            devices
        }
        _ => all_rows(prj, idx, &cols),
    };
    let table = table(&cols, &devices);
    let shown = cols.shown;
    let kept = Kept { rest, info: prj.info.clone(), pages: prj.pages.clone(), sections: prj.sections.clone(), page_types: prj.page_types.clone(), index: idx.devices.clone(), shown, devices };
    (table, Some(kept))
}

/// The devices whose rows may differ from the kept ones; none when all may. A row shows its device (data, name, functions),
/// the first of its functions with the texts of the page it is on, and the page, column and row of that.
fn changed(last: &Kept, prj: &Project, idx: &Index, rest: &Arc<Project>) -> Option<BTreeSet<String>> {
    if last.info != prj.info || last.sections != prj.sections || last.page_types != prj.page_types || last.pages.len() != prj.pages.len() {
        return None;
    }
    let mut tags = BTreeSet::new();
    if !Arc::ptr_eq(&last.rest, rest) {
        // Another device, or another name of one, is of that device alone.
        let others = Project { devices: last.rest.devices.clone(), names: last.rest.names.clone(), ..Project::clone(rest) };
        if others != *last.rest {
            return None;
        }
        differing(last.rest.devices.iter(), rest.devices.iter(), &mut tags);
        differing(last.rest.names.iter(), rest.names.iter(), &mut tags);
    }
    for (was, now) in last.pages.as_arcs().iter().zip(prj.pages.as_arcs()) {
        if Arc::ptr_eq(was, now) || was == now {
            continue;
        }
        // The name, the place in the structure and the frame of a page show in the references to other pages too.
        if without_content(was) != without_content(now) {
            return None;
        }
        tags.extend(was.symbols.iter().chain(&now.symbols).map(|s| s.tag.clone()));
    }
    differing(last.index.iter(), idx.devices.iter(), &mut tags);
    tags.extend(last.devices.iter().filter(|d| d.placement).map(|d| d.tag.clone()));
    Some(tags)
}

/// The page without what is drawn on it.
fn without_content(page: &Page) -> Page {
    let mut p = page.clone();
    (p.symbols, p.wires, p.texts) = (Vec::new(), Vec::new(), Vec::new());
    p
}

/// Adds the keys whose values differ between `a` and `b`, both in the order of their keys.
fn differing<'a, V: PartialEq + 'a>(a: impl Iterator<Item = (&'a String, &'a V)>, b: impl Iterator<Item = (&'a String, &'a V)>, tags: &mut BTreeSet<String>) {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let (mut a, mut b) = (a.peekable(), b.peekable());
    loop {
        let order = match (a.peek(), b.peek()) {
            (Some(x), Some(y)) => x.0.cmp(y.0),
            (Some(_), None) => Less,
            (None, Some(_)) => Greater,
            (None, None) => return,
        };
        let x = if order == Greater { None } else { a.next() };
        let y = if order == Less { None } else { b.next() };
        if order != Equal || x.map(|x| x.1) != y.map(|y| y.1) {
            tags.extend(x.or(y).map(|(tag, _)| tag.clone()));
        }
    }
}

impl<'a> Columns<'a> {
    fn of(prj: &'a Project, idx: &Index, units: &ViewUnits) -> Self {
        let has = |key: &str| prj.devices.keys().any(|tag| prj.device_own(tag, key).is_some_and(|v| !v.trim().is_empty()));
        let mut parts: HashMap<&str, Option<Cow<Part>>> = HashMap::new();
        for r in prj.devices.iter().filter(|(tag, d)| !d.parts.is_empty() && idx.devices.contains_key(*tag)).flat_map(|(_, d)| &d.parts) {
            parts.entry(r.number.as_str()).or_insert_with(|| openecraft_core::parts::find_part(prj, None, &r.number));
        }
        let used = (0..PART_COLUMNS.len()).filter(|c| parts.values().flatten().any(|p| !(PART_COLUMNS[*c].2)(p).trim().is_empty())).collect();
        let shown = Shown { parts: used, typed: has(TYPE_DESIGNATION), further: has(FURTHER_DESIGNATIONS) };
        Columns { shown, parts, props: tables::property_columns(prj, TableKind::Devices, units) }
    }
}

/// The rows of every device, in the order of the list.
fn all_rows(prj: &Project, idx: &Index, cols: &Columns) -> Vec<DeviceRows> {
    idx.sorted_tags().into_iter().filter_map(|tag| rows(prj, tag, &idx.devices[tag], cols)).collect()
}

/// The rows of the device `tag`: one per part, the device's own values in the first, the tag in every row
/// (forms leave it blank in the further rows with `blank_repeats`).
fn rows(prj: &Project, tag: &str, dev: &DeviceEntry, cols: &Columns) -> Option<DeviceRows> {
    let loc = *dev.mains.first().or(dev.others.first()).or(dev.auxs.first()).or(dev.overviews.first())?;
    #[cfg(test)]
    MADE.set(MADE.get() + 1);
    let inst = prj.pages[loc.page].symbols.iter().find(|s| s.id == loc.sym_id);
    let (name, ftext) = inst
        .map(|s| (openecraft_core::properties::main_function_text(prj, s, dev.mains.len(), dev.others.len()), openecraft_core::text::function_text(prj, loc.page, s).to_string()))
        .unwrap_or_default();
    let data = prj.devices.get(tag);
    let refs: Vec<Option<&PartRef>> = data.filter(|d| !d.parts.is_empty()).map_or_else(|| vec![None], |d| d.parts.iter().map(Some).collect());
    let mut out = Vec::with_capacity(refs.len());
    for (i, r) in refs.into_iter().enumerate() {
        let part = r.and_then(|r| cols.parts.get(r.number.as_str())).and_then(Option::as_deref);
        let number = r.map(|r| if r.pieces() > 1 { format!("{}× {}", r.pieces(), r.number) } else { r.number.clone() }).unwrap_or_default();
        let part_desc = part.map(|p| p.description_in(&prj.languages.source).to_string()).unwrap_or_default();
        let mut row = if i == 0 {
            vec![tag.to_string(), name.clone(), ftext.replace('\n', " "), loc_str(prj, loc.page, loc.pos), dev.auxs.len().to_string(), number]
        } else {
            vec![tag.to_string(), String::new(), String::new(), String::new(), String::new(), number]
        };
        row.extend(cols.shown.parts.iter().map(|c| part.map(|p| (PART_COLUMNS[*c].2)(p).to_string()).unwrap_or_default()));
        if cols.shown.typed {
            row.push(if i == 0 { openecraft_core::structure::type_designation(prj, tag).unwrap_or_default() } else { String::new() });
        }
        if cols.shown.further {
            row.push(if i == 0 { openecraft_core::structure::further_designations(prj, tag).join(", ") } else { String::new() });
        }
        row.push(data.filter(|d| i == 0 && !d.description.is_empty()).map_or(part_desc, |d| d.description.clone()));
        if i == 0 {
            // Only for the property columns: without them the symbols are not kept, and a device without data would be
            // looked for on all pages.
            let obj = (!cols.props.is_empty()).then(|| tables::object_of(prj, TableKind::Devices, tag)).flatten();
            row.extend(cols.props.iter().map(|c| obj.as_ref().map(|o| tables::property_cell(prj, o, c)).unwrap_or_default()));
        } else {
            row.resize(row.len() + cols.props.len(), String::new());
        }
        out.push(row);
    }
    Some(DeviceRows { tag: tag.to_string(), rows: out, target: (loc.page, loc.sym_id), placement: inst.is_some_and(|s| s.is_placement()) })
}

fn table(cols: &Columns, devices: &[DeviceRows]) -> Table {
    let mut heads = vec![
        (tr_const!("Device tag"), 1.2),
        (tr_const!("Main function"), 2.0),
        (tr_const!("Function text"), 2.0),
        (tr_const!("Location"), 1.0),
        (tr_const!("Aux. functions"), 1.6),
        (tr_const!("Part number"), 1.6),
    ];
    heads.extend(cols.shown.parts.iter().map(|c| (PART_COLUMNS[*c].0, PART_COLUMNS[*c].1)));
    if cols.shown.typed {
        heads.push((tr_const!("Type designation (%)"), 1.6));
    }
    if cols.shown.further {
        heads.push((tr_const!("Further reference designations"), 2.0));
    }
    heads.push((tr_const!("Description"), 3.0));
    let mut t = Table::with_widths(&heads);
    t.other_tag_columns = vec![0];
    t.device_link_columns = vec![0];
    for c in &cols.props {
        t.headers.push(c.name.clone().into());
        t.widths.push(1.2);
    }
    for d in devices {
        for row in &d.rows {
            t.push(row.clone(), Some(d.target));
        }
    }
    t
}
