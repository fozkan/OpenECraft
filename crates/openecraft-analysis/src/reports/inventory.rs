//! The report types of roadmap F14.1 that list what a project holds: its parts per device,
//! plugs, companies, symbols, forms, plot frames and options.

use openecraft_core::bill::{self, Scope};
use openecraft_core::harness::Wired;
use openecraft_core::index::Index;
use openecraft_core::model::*;
use openecraft_core::netlist::Netlist;
use openecraft_core::parts::Part;
use openecraft_core::production::Ends;
use openecraft_core::table::Table;
use openecraft_core::{forms, frame, options, plugs};
use openecraft_i18n::{tr, tr_const};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A line of the parts list: a part where it is used.
struct Used {
    tag: String,
    /// The assembly that holds the component; empty for a part of the device itself.
    within: String,
    part: String,
    quantity: f32,
    /// More than `quantity` is needed: a length is not known.
    open: bool,
    target: Option<(usize, u64)>,
}

/// Every part of the bill of materials at the place it is used, each assembly followed by its
/// components: the lines the bill of materials sums.
fn used_parts(prj: &Project, idx: &Index, an: &dyn Wired, ends: &Ends) -> Vec<Used> {
    let target = |tag: &str| {
        let dev = idx.devices.get(tag)?;
        let loc = dev.mains.first().or(dev.others.first()).or(dev.auxs.first()).or(dev.overviews.first())?;
        Some((loc.page, loc.sym_id))
    };
    let mut out: Vec<Used> = bill::bill_of_parts(prj, idx, Scope::Project)
        .into_iter()
        .map(|r| Used { target: target(&r.tag), within: r.within.last().cloned().unwrap_or_default(), tag: r.tag, part: r.part, quantity: r.quantity, open: false })
        .collect();
    for super::Loose { part, quantity, open, used } in super::loose_material(prj, idx, an, ends) {
        let tag = used.join(", ");
        let components = openecraft_core::parts::assembly_rows(prj, &part, quantity);
        let target = used.first().and_then(|t| target(t));
        out.push(Used { tag: tag.clone(), within: String::new(), part, quantity, open, target });
        out.extend(components.into_iter().map(|(path, part, quantity)| Used { tag: tag.clone(), within: path.last().cloned().unwrap_or_default(), part, quantity, open, target }));
    }
    out
}

/// The parts list: a row per part of every device, nothing summed.
pub(super) fn parts_list(prj: &Project, idx: &Index, an: &dyn Wired, ends: &Ends) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Device tag"), 1.2),
        (tr_const!("Qty"), 0.5),
        (tr_const!("Unit"), 0.5),
        (tr_const!("Part number"), 1.8),
        (tr_const!("Type number"), 1.4),
        (tr_const!("Manufacturer"), 1.0),
        (tr_const!("Order number"), 1.4),
        (tr_const!("Supplier"), 1.0),
        (tr_const!("Description"), 2.8),
        (tr_const!("Assembly"), 1.4),
    ]);
    t.device_link_columns = vec![0];
    t.other_tag_columns = vec![0];
    let missing = Part { description: tr("(part not in project – synchronize parts)").into(), ..Default::default() };
    let used = used_parts(prj, idx, an, ends);
    // Each part is looked up once, however many devices have it.
    let numbers: BTreeSet<String> = used.iter().map(|u| u.part.clone()).collect();
    let parts: BTreeMap<&str, _> = numbers.iter().filter_map(|n| Some((n.as_str(), openecraft_core::parts::shown_part(prj, n)?))).collect();
    for u in used {
        let p = parts.get(u.part.as_str()).map_or(&missing, |p| p.as_ref());
        // Metered cable or a sleeve without a length: its quantity is not known.
        let number = if u.quantity.fract() == 0.0 { format!("{:.0}", u.quantity) } else { format!("{:.2}", u.quantity) };
        let qty = if u.quantity == 0.0 { "?".into() } else if u.open { format!("{number} + ?") } else { number };
        t.push(vec![u.tag, qty, p.quantity_unit.clone(), u.part, p.type_number.clone(), p.manufacturer.clone(), p.order_number.clone(), p.supplier.clone(), p.description.clone(), u.within], u.target);
    }
    t
}

/// The manufacturers, then the suppliers, of the parts used, each with its part numbers; the parts
/// that name none come last with an empty name.
pub(super) fn companies(prj: &Project, idx: &Index, an: &dyn Wired, ends: &Ends) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Role"), 0.8),
        (tr_const!("Company"), 1.6),
        (tr_const!("Parts"), 0.5),
        (tr_const!("Part numbers"), 5.0),
    ]);
    let used: BTreeSet<String> = used_parts(prj, idx, an, ends).into_iter().map(|u| u.part).collect();
    let used: Vec<_> = used.iter().map(|n| (n, openecraft_core::parts::find_part(prj, None, n))).collect();
    for (role, supplier) in [(tr("Manufacturer"), false), (tr("Supplier"), true)] {
        let of = |p: &Part| if supplier { p.supplier.trim().to_string() } else { p.manufacturer.trim().to_string() };
        let mut by_name: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for (number, part) in &used {
            by_name.entry(part.as_deref().map(of).unwrap_or_default()).or_default().push(number);
        }
        let mut names: Vec<&str> = by_name.keys().map(String::as_str).collect();
        names.sort_by(|a, b| a.is_empty().cmp(&b.is_empty()).then_with(|| natural_cmp(a, b)));
        for name in names {
            let numbers = &by_name[name];
            t.push(vec![role.into(), name.into(), numbers.len().to_string(), numbers.join(", ")], None);
        }
    }
    t
}

/// The plugs with their pins, how many are connected, their counterpart, parts and pages.
pub(super) fn plug_overview(prj: &Project, nl: &Netlist, open: &Netlist) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Plug"), 0.8),
        (tr_const!("Description"), 1.8),
        (tr_const!("Pins"), 0.5),
        (tr_const!("Connected"), 0.6),
        (tr_const!("Unused"), 0.5),
        (tr_const!("Counterpart"), 0.8),
        (tr_const!("Parts"), 1.6),
        (tr_const!("Pages"), 1.0),
    ]);
    t.other_tag_columns = vec![0, 5];
    for (plug, rows) in plugs::all_rows(prj, nl, open) {
        let connected = rows.iter().filter(|r| !r.socket.is_empty() || !r.pin.is_empty()).count();
        let unused = rows.iter().filter(|r| r.pins.is_empty()).count();
        let pages: BTreeSet<usize> = rows.iter().flat_map(|r| &r.pins).map(|p| p.page).collect();
        let data = prj.devices.get(&plug);
        let parts: Vec<String> = data.iter().flat_map(|d| &d.parts).map(|r| if r.count > 1 { format!("{}× {}", r.count, r.number) } else { r.number.clone() }).collect();
        let target = rows.iter().find_map(|r| r.pins.first()).map(|p| (p.page, p.id));
        t.push(
            vec![
                plug.clone(),
                data.map(|d| d.description.clone()).unwrap_or_default(),
                rows.len().to_string(),
                connected.to_string(),
                unused.to_string(),
                plugs::counterpart(prj, &plug).unwrap_or_default(),
                parts.join(", "),
                page_names(prj, &pages),
            ],
            target,
        );
    }
    t
}

fn page_names(prj: &Project, pages: &BTreeSet<usize>) -> String {
    pages.iter().map(|&i| prj.page_full_name(&prj.pages[i])).collect::<Vec<_>>().join(", ")
}

/// The symbols drawn on the pages with how often and where; a key no library has is listed without a name.
pub(super) fn symbol_overview(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Symbol"), 2.0),
        (tr_const!("Key"), 1.4),
        (tr_const!("Category"), 1.2),
        (tr_const!("Library"), 0.8),
        (tr_const!("Count"), 0.5),
        (tr_const!("Pages"), 2.4),
    ]);
    /// How often a symbol is placed, its pages and its first placement.
    type Use = (usize, BTreeSet<usize>, (usize, u64));
    let mut used: BTreeMap<&str, Use> = BTreeMap::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for s in &pg.symbols {
            let u = used.entry(s.sym.as_str()).or_insert_with(|| (0, BTreeSet::new(), (pi, s.id)));
            u.0 += 1;
            u.1.insert(pi);
        }
    }
    let own: BTreeSet<&str> = prj.symbols.iter().map(|u| u.key.as_str()).collect();
    let mut rows: Vec<_> = used
        .into_iter()
        .map(|(key, u)| {
            let def = prj.symbol(key);
            let (name, category) = def.map(|d| (tr(d.name).to_string(), d.category.title())).unwrap_or_default();
            (name, key, category, u)
        })
        .collect();
    rows.sort_by(|a, b| a.2.cmp(b.2).then_with(|| natural_cmp(&a.0, &b.0)).then_with(|| a.1.cmp(b.1)));
    for (name, key, category, (count, pages, first)) in rows {
        let library = if own.contains(key) { tr("Project") } else { tr("Built-in") };
        t.push(vec![name, key.into(), category.into(), library.into(), count.to_string(), page_names(prj, &pages)], Some(first));
    }
    t
}

/// The forms of the project and those its pages use: title blocks, report forms and schemes and report
/// definitions, each with the pages drawn with it.
pub(super) fn forms_overview(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Type"), 1.0),
        (tr_const!("Name"), 1.6),
        (tr_const!("Report"), 1.6),
        (tr_const!("Title"), 1.8),
        (tr_const!("Drawn"), 0.6),
        (tr_const!("Pages"), 2.4),
    ]);
    let mut push = |kind: &str, name: &str, report: String, title: &str, drawn: bool, pages: &BTreeSet<usize>| {
        let drawn = if drawn { tr("Yes") } else { tr("No") };
        t.push(vec![kind.into(), name.into(), report, title.into(), drawn.into(), page_names(prj, pages)], pages.first().map(|p| (*p, 0)));
    };
    let none = BTreeSet::new();
    let mut blocks: BTreeMap<String, BTreeSet<usize>> = prj.resolved_items("title_block", |s| s.title_block).into_iter().map(|f| (f.name.clone(), BTreeSet::new())).collect();
    let mut by_scheme: BTreeMap<(ReportId, &str), BTreeSet<usize>> = BTreeMap::new();
    for (i, pg) in prj.pages.iter().enumerate() {
        blocks.entry(forms::title_block_name(prj, i)).or_default().insert(i);
        if let PageKind::Report(id) = pg.kind {
            // A scheme that is gone draws the form of the report.
            let scheme = pg.report.as_ref().map(|r| r.scheme.as_str()).filter(|s| prj.library_report_scheme(id, s).is_some()).unwrap_or_default();
            by_scheme.entry((id, scheme)).or_default().insert(i);
        }
    }
    for (name, pages) in &blocks {
        push(tr("Title block"), name, String::new(), "", true, pages);
    }
    let reports: BTreeSet<ReportId> = ReportKind::ALL.into_iter().map(ReportId::from).filter(|id| prj.library_report_form(*id).is_some()).chain(by_scheme.keys().filter(|k| k.1.is_empty()).map(|k| k.0)).collect();
    for id in reports {
        let form = prj.library_report_form(id);
        let title = form.map(|f| f.title.as_str()).unwrap_or_default();
        push(tr("Report form"), "", report_title(prj, id), title, form.is_some_and(|f| f.layout.is_some()), by_scheme.get(&(id, "")).unwrap_or(&none));
    }
    for s in forms::schemes(prj) {
        push(tr("Report scheme"), &s.name, report_title(prj, s.kind), &s.form.title, s.form.layout.is_some(), by_scheme.get(&(s.kind, s.name.as_str())).unwrap_or(&none));
    }
    for d in forms::report_definitions(prj) {
        let id = ReportId::new(&d.name);
        let pages: BTreeSet<usize> = by_scheme.iter().filter(|(k, _)| k.0 == id).flat_map(|(_, p)| p).copied().collect();
        push(tr("Report definition"), &d.name, String::new(), &d.title, false, &pages);
    }
    t
}

/// The title of a report, also of one the project defines.
fn report_title(prj: &Project, id: ReportId) -> String {
    match prj.library_report_definition(id.as_str()) {
        Some(d) if id.builtin().is_none() && !d.title.is_empty() => d.title.clone(),
        _ => id.title(),
    }
}

/// The plot frames of the project and those its pages use, with their size, path areas and pages.
pub(super) fn frame_overview(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Plot frame"), 1.6),
        (tr_const!("Format"), 2.0),
        (tr_const!("Columns"), 0.6),
        (tr_const!("Rows"), 0.6),
        (tr_const!("Column numbering"), 1.2),
        (tr_const!("Title block"), 1.0),
        (tr_const!("Pages"), 2.4),
    ]);
    let mut used: BTreeMap<String, BTreeSet<usize>> = prj.resolved_items("plot_frame", |s| s.plot_frame).into_iter().map(|f| (f.name.clone(), BTreeSet::new())).collect();
    for i in 0..prj.pages.len() {
        used.entry(frame::page_frame_name(prj, i).to_string()).or_default().insert(i);
    }
    for (name, pages) in used {
        let f = frame::find(prj, &name);
        let row = vec![frame::display_name(&name), f.summary(), f.column_count().to_string(), f.row_count().to_string(), f.column_numbering.title(), f.title_block.clone(), page_names(prj, &pages)];
        t.push(row, pages.first().map(|p| (*p, 0)));
    }
    t
}

/// The project options with their condition, whether they are switched on and what belongs to them.
pub(super) fn options_overview(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Option"), 1.2),
        (tr_const!("Description"), 2.4),
        (tr_const!("Condition"), 1.8),
        (tr_const!("Active"), 0.6),
        (tr_const!("Pages"), 0.5),
        (tr_const!("Elements"), 0.6),
    ]);
    if prj.model_options.options.is_empty() {
        return t;
    }
    // Read once for all options: where each object is, a page itself before what is on it.
    let mut at: HashMap<u64, (usize, u64)> = HashMap::new();
    for (i, pg) in prj.pages.iter().enumerate() {
        at.entry(pg.id).or_insert((i, 0));
        for id in options::item_ids(pg) {
            at.entry(id).or_insert((i, id));
        }
    }
    for (o, pages) in prj.model_options.options.iter().zip(options::page_counts(prj)) {
        let active = if o.active { tr("Yes") } else { tr("No") };
        // The first page with something of it, at the page itself where that belongs to it; none while it is switched off.
        let target = o.members.iter().filter_map(|id| at.get(id)).min().copied();
        t.push(vec![o.name.clone(), o.description.clone(), o.condition.clone(), active.into(), pages.to_string(), (o.members.len() - pages).to_string()], target);
    }
    t
}

#[cfg(test)]
mod tests;
