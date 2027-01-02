//! Editing in tables: devices, connections, terminals, cables, plug pins, PLC points,
//! pages, the project parts and the results of the inspection as rows with editable columns, for changing many at once (filter, fill, find and replace) and for the
//! round trip through a spreadsheet (CSV or an Excel workbook with the row key in the first
//! column).

use openecraft_i18n::{tr, tr_const, tr_fmt};
use crate::index::Index;
use crate::model::*;
use crate::netlist::{pin_designation, Connection, Net, Netlist};
use crate::symbols::Func;
use crate::xlsx::{self, Cell};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TableKind {
    Devices,
    Connections,
    Terminals,
    Cables,
    Plugs,
    Plc,
    Pages,
    Parts,
    /// The circuits of the inspection and test report with their results.
    Inspection,
    /// The data, visual inspection and verdict of the inspection and test report.
    InspectionData,
}

/// A column: English name (CSV header, translated where shown) and whether it can be changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    pub name: &'static str,
    pub editable: bool,
}

const fn col(name: &'static str, editable: bool) -> Column {
    Column { name, editable }
}

const DEVICES: [Column; 5] =
    [col(tr_const!("Device tag"), true), col(tr_const!("Function text"), true), col(tr_const!("Description"), true), col(tr_const!("Part"), true), col(tr_const!("Pages"), false)];
const CONNECTIONS: [Column; 10] = [
    col(tr_const!("From"), false),
    col(tr_const!("To"), false),
    col(tr_const!("Potential"), false),
    col(tr_const!("Wire number"), true),
    col(tr_const!("Colour"), true),
    col(tr_const!("Cross-section"), true),
    col(tr_const!("Cable"), true),
    col(tr_const!("Core"), true),
    col(tr_const!("Pages"), false),
    col(tr_const!("Wire type"), true),
];
const TERMINALS: [Column; 4] = [col(tr_const!("Strip"), true), col(tr_const!("Terminal"), true), col(tr_const!("Function text"), true), col(tr_const!("Pages"), false)];
const CABLES: [Column; 8] = [
    col(tr_const!("Cable"), true),
    col(tr_const!("Type"), true),
    col(tr_const!("Cores"), true),
    col(tr_const!("Cross-section"), true),
    col(tr_const!("Length"), true),
    col(tr_const!("Part"), true),
    col(tr_const!("Description"), true),
    col(tr_const!("Wires"), false),
];
const PLUGS: [Column; 6] = [
    col(tr_const!("Plug"), false),
    col(tr_const!("Pin"), true),
    col(tr_const!("Function text"), true),
    col(tr_const!("Socket side"), false),
    col(tr_const!("Pin side"), false),
    col(tr_const!("Potential"), false),
];
const PLC: [Column; 9] = [
    col(tr_const!("PLC card"), false),
    col(tr_const!("Address"), true),
    col(tr_const!("Direction"), false),
    col(tr_const!("Function text"), true),
    col(tr_const!("Connected"), false),
    col(tr_const!("Page"), false),
    col(tr_const!("Channel"), false),
    col(tr_const!("Data type"), false),
    col(tr_const!("Symbolic address"), true),
];
const PAGES: [Column; 4] = [col(tr_const!("Page"), true), col(tr_const!("Description"), true), col(tr_const!("Page type"), false), col(tr_const!("Released"), false)];
const PARTS: [Column; 17] = [
    col(tr_const!("Part number"), false),
    col(tr_const!("Description"), true),
    col(tr_const!("Manufacturer"), true),
    col(tr_const!("Supplier"), true),
    col(tr_const!("Order number"), true),
    col(tr_const!("Price"), true),
    col(tr_const!("Voltage"), true),
    col(tr_const!("Current"), true),
    col(tr_const!("Devices"), false),
    col(tr_const!("Type number"), true),
    col(tr_const!("Power"), true),
    col(tr_const!("Width (mm)"), true),
    col(tr_const!("Height (mm)"), true),
    col(tr_const!("Depth (mm)"), true),
    col(tr_const!("Weight (kg)"), true),
    col(tr_const!("ERP number"), true),
    col(tr_const!("PDM number"), true),
];
/// The editable columns are the fields of the results (`inspection::Field` by title).
const INSPECTION: [Column; 24] = [
    col(tr_const!("Circuit"), false),
    col(tr_const!("Description"), false),
    col(tr_const!("Protective device"), false),
    col(tr_const!("RCD"), false),
    col(tr_const!("Zs max (Ω)"), false),
    col(tr_const!("Protective conductor (Ω)"), true),
    col(tr_const!("Insulation test voltage (V)"), true),
    col(tr_const!("Insulation L–PE (MΩ)"), true),
    col(tr_const!("Insulation N–PE (MΩ)"), true),
    col(tr_const!("Insulation L–N (MΩ)"), true),
    col(tr_const!("Loop impedance Zs (Ω)"), true),
    col(tr_const!("Voltage drop (%)"), true),
    col(tr_const!("RCD trip current (mA)"), true),
    col(tr_const!("RCD trip time (ms)"), true),
    col(tr_const!("RCD trip time at 5 × IΔn (ms)"), true),
    col(tr_const!("Contact voltage UB (V)"), true),
    col(tr_const!("Polarity"), true),
    col(tr_const!("Phase sequence"), true),
    col(tr_const!("Function test"), true),
    col(tr_const!("Result"), false),
    col(tr_const!("Tested by"), true),
    col(tr_const!("Date"), true),
    col(tr_const!("Test instrument"), true),
    col(tr_const!("Remark"), true),
];
/// The data of the inspection and test report and its visual inspection, one row each.
const INSPECTION_DATA: [Column; 3] = [col(tr_const!("Item"), false), col(tr_const!("Value"), true), col(tr_const!("Note"), false)];

impl TableKind {
    pub const ALL: [TableKind; 10] = [
        TableKind::Devices,
        TableKind::Connections,
        TableKind::Terminals,
        TableKind::Cables,
        TableKind::Plugs,
        TableKind::Plc,
        TableKind::Pages,
        TableKind::Parts,
        TableKind::Inspection,
        TableKind::InspectionData,
    ];

    pub fn title(self) -> &'static str {
        match self {
            TableKind::Devices => tr("Devices"),
            TableKind::Connections => tr("Connections"),
            TableKind::Terminals => tr("Terminals"),
            TableKind::Cables => tr("Cables"),
            TableKind::Plugs => tr("Plugs"),
            TableKind::Plc => tr("PLC"),
            TableKind::Pages => tr("Pages"),
            TableKind::Parts => tr("Parts"),
            TableKind::Inspection => tr("Inspection and test report"),
            TableKind::InspectionData => tr("Inspection and test report: data"),
        }
    }

    /// Name on the command line.
    pub fn key(self) -> &'static str {
        match self {
            TableKind::Devices => "devices",
            TableKind::Connections => "connections",
            TableKind::Terminals => "terminals",
            TableKind::Cables => "cables",
            TableKind::Plugs => "plugs",
            TableKind::Plc => "plc",
            TableKind::Pages => "pages",
            TableKind::Parts => "parts",
            TableKind::Inspection => "inspection",
            TableKind::InspectionData => "inspection_data",
        }
    }

    pub fn from_key(s: &str) -> Option<TableKind> {
        TableKind::ALL.into_iter().find(|k| k.key() == s.trim().to_ascii_lowercase())
    }

    pub fn columns(self) -> &'static [Column] {
        match self {
            TableKind::Devices => &DEVICES,
            TableKind::Connections => &CONNECTIONS,
            TableKind::Terminals => &TERMINALS,
            TableKind::Cables => &CABLES,
            TableKind::Plugs => &PLUGS,
            TableKind::Plc => &PLC,
            TableKind::Pages => &PAGES,
            TableKind::Parts => &PARTS,
            TableKind::Inspection => &INSPECTION,
            TableKind::InspectionData => &INSPECTION_DATA,
        }
    }

    /// Index of a column by its English name (case-insensitive).
    pub fn column(self, name: &str) -> Option<usize> {
        self.columns().iter().position(|c| c.name.eq_ignore_ascii_case(name.trim()))
    }
}

mod registry;
pub use registry::{cell_object, class_of, column_count, column_index, column_property, filter_rows, object_of, property_cell, property_cell_with, property_columns, rows_in, rows_with, PropColumn, ViewUnits};

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Identifies the row: device tag, first wire id of a connection, terminal symbol id.
    pub key: String,
    pub cells: Vec<String>,
    /// Page and item to jump to.
    pub target: Option<(usize, u64)>,
    /// Lies (partly) on a released page: cannot be changed.
    pub locked: bool,
}

fn pages_text(prj: &Project, pages: impl IntoIterator<Item = usize>) -> String {
    let mut v: Vec<usize> = pages.into_iter().collect();
    v.sort();
    v.dedup();
    v.iter().map(|&p| prj.pages[p].name.clone()).collect::<Vec<_>>().join(", ")
}

/// Symbol whose function text stands for the device: the main function, else the first.
fn device_symbol(idx: &Index, tag: &str) -> Option<(usize, u64)> {
    let dev = idx.devices.get(tag)?;
    dev.mains.first().or(dev.others.first()).or(dev.auxs.first()).or(dev.overviews.first()).map(|l| (l.page, l.sym_id))
}

fn symbol(prj: &Project, at: (usize, u64)) -> Option<&SymbolInst> {
    prj.pages.get(at.0)?.symbols.iter().find(|s| s.id == at.1)
}

/// The devices of the device list without a symbol, by tag: not those of inactive options, nor data kept under the tag
/// of a cable.
fn unplaced_devices<'a>(prj: &'a Project, idx: &Index) -> Vec<(&'a String, &'a DeviceData)> {
    let off: std::collections::HashSet<&str> = prj.switched_off().flat_map(|item| item.symbols()).map(|s| s.tag.as_str()).collect();
    let mut v: Vec<_> = prj.devices.iter().filter(|(tag, _)| !tag.is_empty() && !idx.devices.contains_key(*tag) && !off.contains(tag.as_str()) && prj.cable(tag).is_none()).collect();
    v.sort_by(|a, b| natural_cmp(a.0, b.0));
    v
}

/// Connections that are in a table: nets of `open` with wires, or their wires when
/// the project numbers every wire ([`crate::wirenum::units`]).
fn connection_nets<'a>(prj: &Project, open: &'a Netlist) -> Vec<std::borrow::Cow<'a, Net>> {
    crate::wirenum::units(prj, open).into_iter().filter(|n| !n.wires.is_empty()).collect()
}

fn net_key(net: &Net) -> String {
    net.wires.iter().map(|w| w.1).min().unwrap_or(0).to_string()
}

/// The rows of a table. `nl`: potentials, `open`: connections (terminal sides apart).
pub fn rows(prj: &Project, nl: &Netlist, open: &Netlist, kind: TableKind) -> Vec<Row> {
    rows_of(prj, nl, open, &cored_for(prj, nl, open, kind), kind)
}

/// The connections [`rows_of`] needs for a table of `kind`: those of the cable cores for the
/// connection table ([`crate::netlist::cored`]), none for the others.
pub fn cored_for(prj: &Project, nl: &Netlist, open: &Netlist, kind: TableKind) -> Vec<Connection> {
    if kind == TableKind::Connections { crate::netlist::cored(prj, nl, open) } else { Vec::new() }
}

/// [`rows`] with the connections of the cable cores at least (an analysis' connections, or
/// [`cored_for`]): the connection table reads the cable and core of a wire through them.
#[allow(clippy::too_many_lines)]
pub fn rows_of(prj: &Project, nl: &Netlist, open: &Netlist, connections: &[Connection], kind: TableKind) -> Vec<Row> {
    let mut out = Vec::new();
    // What the lists of connections, pins and points show as connected; the inspection is of the closed circuits.
    let drawn = matches!(kind, TableKind::Connections | TableKind::Terminals | TableKind::Plugs | TableKind::Plc).then(|| crate::netlist::as_drawn(prj, nl));
    let nl = drawn.as_deref().unwrap_or(nl);
    match kind {
        TableKind::Devices => {
            let idx = Index::build(prj);
            for tag in idx.sorted_tags() {
                let dev = &idx.devices[tag];
                let locs: Vec<_> = dev.mains.iter().chain(&dev.auxs).chain(&dev.others).chain(&dev.overviews).collect();
                let target = device_symbol(&idx, tag);
                let data = prj.devices.get(tag);
                out.push(Row {
                    key: tag.clone(),
                    cells: vec![
                        tag.clone(),
                        target.and_then(|t| symbol(prj, t)).map(|s| s.function_text.clone()).unwrap_or_default(),
                        data.map(|d| d.description.clone()).unwrap_or_default(),
                        data.and_then(|d| d.first_part()).map(|r| r.number.clone()).unwrap_or_default(),
                        pages_text(prj, locs.iter().map(|l| l.page)),
                    ],
                    target,
                    locked: locs.iter().any(|l| prj.pages[l.page].locked),
                });
            }
            // The devices no symbol stands for yet: they lead nowhere and have no function text.
            for (tag, d) in unplaced_devices(prj, &idx) {
                let part = d.parts.first().map(|r| r.number.clone()).unwrap_or_default();
                out.push(Row { key: tag.clone(), cells: vec![tag.clone(), String::new(), d.description.clone(), part, String::new()], target: None, locked: false });
            }
        }
        TableKind::Connections => {
            let points = crate::model::connection::Index::all(prj);
            let cores = crate::netlist::wire_cores(connections);
            for net in connection_nets(prj, open).iter().map(|u| &**u) {
                // `wirenum::wires_of` with the page of each wire.
                let mut on: Vec<(usize, &Wire)> = net.wires.iter().filter_map(|&(pi, id)| Some((pi, prj.pages[pi].wires.iter().find(|w| w.id == id)?))).collect();
                on.sort_by_key(|(_, w)| w.id);
                let wires: Vec<&Wire> = on.iter().map(|&(_, w)| w).collect();
                let mut ends: Vec<String> = net
                    .pins
                    .iter()
                    .filter(|p| prj.symbol(&prj.pages[p.page].symbols[p.sym].sym).is_some_and(|d| d.func.has_tag()))
                    .map(|p| pin_designation(prj, *p))
                    .collect();
                ends.sort_by(|a, b| natural_cmp(a, b));
                ends.dedup();
                let first = |f: fn(&Wire) -> &String| wires.iter().map(|w| f(w)).find(|v| !v.is_empty()).cloned().unwrap_or_default();
                // The cable and core as the connections read them from the core rows.
                let cable_core = |i: usize| {
                    let read = on.iter().map(|&(pi, w)| cores.get(&(pi, w.id)).copied().unwrap_or((&w.cable, &w.core)));
                    read.map(|(cable, core)| [cable, core][i]).find(|v| !v.is_empty()).unwrap_or_default().to_string()
                };
                let potential = crate::potentials::potential_of(prj, nl, net);
                let page = net.wires.iter().map(|w| w.0).min().unwrap_or(0);
                out.push(Row {
                    key: net_key(net),
                    cells: vec![
                        ends.first().cloned().unwrap_or_default(),
                        ends.get(1..).map(|r| r.join(", ")).unwrap_or_default(),
                        potential,
                        crate::wirenum::number_in(prj, &points, net),
                        first(|w| &w.color),
                        first(|w| &w.cross_section),
                        cable_core(0),
                        cable_core(1),
                        pages_text(prj, net.wires.iter().map(|w| w.0)),
                        first(|w| &w.wire_type),
                    ],
                    target: net.wires.iter().map(|w| w.1).min().map(|id| (page, id)),
                    locked: net.wires.iter().any(|w| prj.pages[w.0].locked),
                });
            }
            out.sort_by(|a, b| natural_cmp(&a.cells[0], &b.cells[0]).then_with(|| natural_cmp(&a.cells[1], &b.cells[1])));
        }
        TableKind::Terminals => {
            for strip in crate::strips::strip_tags(prj) {
                for t in crate::strips::terminals(prj, &strip) {
                    let s = &prj.pages[t.page].symbols[t.sym];
                    out.push(Row {
                        key: t.id.to_string(),
                        cells: vec![strip.clone(), t.key.clone(), s.function_text.clone(), prj.pages[t.page].name.clone()],
                        target: Some((t.page, t.id)),
                        locked: prj.pages[t.page].locked,
                    });
                }
            }
        }
        TableKind::Cables => {
            for c in &prj.cables {
                let wires: Vec<(usize, u64)> =
                    prj.pages.iter().enumerate().flat_map(|(pi, pg)| pg.wires.iter().filter(|w| w.cable == c.tag).map(move |w| (pi, w.id))).collect();
                out.push(Row {
                    key: c.id.to_string(),
                    cells: vec![
                        c.tag.clone(),
                        c.cable_type.clone(),
                        c.cores.clone(),
                        c.cross_section.clone(),
                        if c.length > 0.0 { format!("{}", c.length) } else { String::new() },
                        c.part.clone(),
                        c.description.clone(),
                        wires.len().to_string(),
                    ],
                    target: wires.first().copied(),
                    locked: false,
                });
            }
        }
        TableKind::Plugs => {
            for plug in crate::plugs::plug_tags(prj) {
                for r in crate::plugs::rows(prj, &plug, nl, open) {
                    let Some(first) = r.pins.first() else { continue };
                    out.push(Row {
                        key: first.id.to_string(),
                        cells: vec![plug.clone(), r.label.clone(), r.function_text.clone(), r.socket.clone(), r.pin.clone(), r.potential.clone()],
                        target: Some((first.page, first.id)),
                        locked: r.pins.iter().any(|p| prj.pages[p.page].locked),
                    });
                }
            }
        }
        TableKind::Plc => {
            for p in crate::plc::points(prj, nl) {
                let dir = match p.io_kind() {
                    "CS" => tr("Card supply"),
                    "PS" => tr("Power supply"),
                    _ if p.direction.is_none() => tr("Unknown"),
                    _ if p.input => tr("Input"),
                    _ => tr("Output"),
                };
                out.push(Row {
                    key: p.channel_index.map(|i|format!("{}:{i}",p.id)).unwrap_or_else(||p.id.to_string()),
                    cells: vec![p.card.clone(), p.address.clone(), dir.to_string(), p.function_text.clone(), p.connected.clone(), prj.pages[p.page].name.clone(),p.channel.clone(),p.data_type.clone(),p.symbolic.clone()],
                    target: Some((p.page, p.id)),
                    locked: prj.pages[p.page].locked,
                });
            }
        }
        TableKind::Pages => {
            for (i, pg) in prj.pages.iter().enumerate() {
                out.push(Row {
                    key: pg.id.to_string(),
                    cells: vec![pg.name.clone(), pg.description.clone(), pg.kind.label(), if pg.locked { tr("yes").to_string() } else { String::new() }],
                    target: Some((i, 0)),
                    locked: pg.locked,
                });
            }
        }
        TableKind::Parts => {
            for stored in &prj.parts {
                let part = crate::parts::shown(prj, std::borrow::Cow::Borrowed(stored));
                let number = |v: f32| if v > 0.0 { v.to_string() } else { String::new() };
                let used = prj.devices.values().filter(|d| d.parts.iter().any(|r| r.number == part.number)).count();
                out.push(Row {
                    key: part.number.clone(),
                    cells: vec![
                        part.number.clone(),
                        part.description.clone(),
                        part.manufacturer.clone(),
                        part.supplier.clone(),
                        part.order_number.clone(),
                        number(part.price),
                        part.voltage.clone(),
                        part.current.clone(),
                        used.to_string(),
                        part.type_number.clone(),
                        part.power.clone(),
                        number(part.width),
                        number(part.height),
                        number(part.depth),
                        number(part.weight),
                        part.erp_number.clone(),
                        part.pdm_number.clone(),
                    ],
                    target: None,
                    locked: false,
                });
            }
        }
        TableKind::Inspection => out = inspection_rows(prj, nl, open),
        TableKind::InspectionData => out = inspection_data_rows(prj, nl, open),
    }
    out
}

/// The circuits of the inspection and test report with their results.
fn inspection_rows(prj: &Project, nl: &Netlist, open: &Netlist) -> Vec<Row> {
    use crate::inspection::Field;
    let mut out = Vec::new();
    for c in crate::inspection::circuits(prj, nl, &crate::netlist::connections(prj, nl, open)) {
        let mut cells = vec![c.circuit.clone(), c.description.clone().unwrap_or_default(), c.device_text(), c.rcd_text(), c.zs_max.map(|v| format!("{v:.2}")).unwrap_or_default()];
        cells.extend(Field::ALL.iter().filter(|f| f.is_test()).map(|f| c.cell(*f)));
        cells.push(c.verdict.title().into());
        cells.extend(Field::ALL.iter().filter(|f| !f.is_test()).map(|f| c.cell(*f)));
        out.push(Row { key: c.circuit.clone(), cells, target: Some(c.target), locked: false });
    }
    out
}

/// The data of the report (key: the field), the items of the visual inspection (key:
/// `check.<item>`, own items `own.<n>` with their text as `own.<n>.title`; the last row
/// adds one), the values of the sources of SELV, PELV and separated circuits (key:
/// `source.<device>.<field>`) and the limits (key: `limit.<name>`).
fn inspection_data_rows(prj: &Project, nl: &Netlist, open: &Netlist) -> Vec<Row> {
    use crate::inspection::{answer_text, Report, SourceField, CHECKS};
    let report = Report::of(prj, nl, &crate::netlist::connections(prj, nl, open));
    let h = &report.header;
    let row = |key: String, cells: Vec<String>, target| Row { key, cells, target, locked: false };
    let answers = || tr("OK, Not OK or Not applicable").to_string();
    let mut out: Vec<Row> = report
        .header_fields()
        .into_iter()
        .map(|f| {
            let note = if f.is_answer() { answers() } else { report.limit(f.key()).map(|l| l.text()).unwrap_or_default() };
            row(f.key().into(), vec![f.title().into(), f.display(h), note], None)
        })
        .collect();
    for (key, title) in CHECKS {
        let a = h.checks.get(key).map(|a| answer_text(a)).unwrap_or_default();
        out.push(row(format!("check.{key}"), vec![tr(title).into(), a, answers()], None));
    }
    for (i, c) in h.own_checks.iter().enumerate() {
        out.push(row(format!("own.{}.title", i + 1), vec![tr_fmt!("Own item {}", i + 1), c.title.clone(), tr("Empty: removes the item").into()], None));
        out.push(row(format!("own.{}", i + 1), vec![c.title.clone(), answer_text(&c.answer), answers()], None));
    }
    out.push(row(format!("own.{}.title", h.own_checks.len() + 1), vec![tr("New own item of the visual inspection").into(), String::new(), String::new()], None));
    for s in &report.sources {
        for f in SourceField::ALL {
            let note = match f {
                SourceField::Measure => tr("SELV, PELV, Electrical separation or none").to_string(),
                _ => s.limits.get(&s.result.measure).and_then(|l| l.iter().find(|l| l.key == f.key())).map(|l| l.text()).unwrap_or_default(),
            };
            out.push(row(format!("source.{}.{}", s.device, f.key()), vec![format!("{}: {}", s.device, f.title()), f.display(&s.result), note], Some(s.target)));
        }
    }
    for l in &report.settings {
        let title = crate::inspection::LIMITS.iter().find(|x| x.0 == l.key).map_or("", |x| x.1);
        let note = tr_fmt!("Default {} ({})", crate::inspection::limit_text(l.default), l.source);
        out.push(row(format!("limit.{}", l.key), vec![tr(title).into(), crate::inspection::limit_text(l.value), note], None));
    }
    out
}

/// A price or length typed into a cell of `column` (`1,5` or `1.5`; empty is 0): not negative.
fn amount(column: &'static str, value: &str) -> Result<f32, String> {
    if value.is_empty() {
        return Ok(0.0);
    }
    let v = value.replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite()).ok_or_else(|| tr_fmt!("Not a number: {}", value))?;
    if v < 0.0 {
        return Err(tr_fmt!("{} must not be negative", tr(column)));
    }
    Ok(v.abs())
}

/// Sets a number field; whether it changed.
fn set_amount(field: &mut f32, value: f32) -> bool {
    let changed = (*field - value).abs() > f32::EPSILON;
    *field = value;
    changed
}

/// Sets a text field; whether it changed.
fn set_text(field: &mut String, value: &str) -> bool {
    if field == value {
        return false;
    }
    *field = value.to_string();
    true
}

/// A placed symbol by its id: page and index.
fn symbol_at(prj: &Project, id: u64) -> Option<(usize, usize)> {
    prj.pages.iter().enumerate().find_map(|(pi, pg)| pg.symbols.iter().position(|s| s.id == id).map(|si| (pi, si)))
}

/// The refusal of a row on released pages: their list stays for the next revision (`crate::model::released`).
fn locked_error(prj: &Project, pages: impl IntoIterator<Item = u64>) -> String {
    crate::model::released::Refusal::of(prj, pages).refuse()
}

/// Changes one cell. Returns whether something changed.
#[allow(clippy::too_many_lines)]
fn set(prj: &mut Project, open: &Netlist, kind: TableKind, key: &str, column: usize, value: &str) -> Result<bool, String> {
    let Some(c) = kind.columns().get(column) else { return Err(tr_fmt!("Unknown column: {}", column)) };
    if !c.editable {
        return Err(tr_fmt!("Column {} cannot be changed", tr(c.name)));
    }
    let name = c.name;
    let value = value.trim();
    match kind {
        TableKind::Devices => {
            let idx = Index::build(prj);
            let unplaced = Default::default();
            let dev = match idx.devices.get(key) {
                Some(dev) => dev,
                None if prj.devices.contains_key(key) => &unplaced,
                None => return Err(tr_fmt!("No device {}", key)),
            };
            let pages = dev.mains.iter().chain(&dev.auxs).chain(&dev.others).chain(&dev.overviews).map(|l| prj.pages[l.page].id);
            let released = crate::model::released::Refusal::of(prj, pages);
            if !released.is_empty() {
                return Err(released.refuse());
            }
            match column {
                0 => {
                    if value == key {
                        return Ok(false);
                    }
                    if value.is_empty() || idx.devices.contains_key(value) || prj.devices.contains_key(value) {
                        return Err(tr_fmt!("Device {} already exists", value));
                    }
                    crate::ops::rename_device(prj, key, value);
                }
                1 => {
                    let Some((page, id)) = device_symbol(&idx, key) else {
                        return if value.is_empty() { Ok(false) } else { Err(tr_fmt!("{} has no symbol for a function text", key)) };
                    };
                    let s = prj.pages[page].symbols.iter_mut().find(|s| s.id == id).unwrap();
                    let text = value.replace("\\n", "\n");
                    if s.function_text == text {
                        return Ok(false);
                    }
                    s.function_text = text;
                }
                2 => {
                    let d = prj.devices.entry(key.to_string()).or_default();
                    if d.description == value {
                        return Ok(false);
                    }
                    d.description = value.to_string();
                }
                _ => {
                    let d = prj.devices.entry(key.to_string()).or_default();
                    match (d.first_part_at().map(|i| (i, d.parts[i].number.as_str())), value.is_empty()) {
                        (Some((_, n)), _) if n == value => return Ok(false),
                        (None, true) => return Ok(false),
                        (Some((i, _)), true) => {
                            // The row goes with its accessories (roadmap 2.22).
                            match d.parts[i].id {
                                0 => drop(d.parts.remove(i)),
                                id => drop(crate::model::part_refs::remove(&mut d.parts, id)),
                            }
                        }
                        (_, false) => d.set_first_part(value),
                    }
                }
            }
        }
        TableKind::Connections => {
            let id: u64 = key.parse().map_err(|_| tr_fmt!("No connection {}", key))?;
            let Some(net) = crate::wirenum::unit_of_wire(prj, open, id) else { return Err(tr_fmt!("No connection {}", key)) };
            let net = &net;
            if net.wires.iter().any(|w| prj.pages[w.0].locked) {
                return Err(locked_error(prj, net.wires.iter().map(|w| prj.pages[w.0].id)));
            }
            if column == 3 {
                if crate::wirenum::number_of(prj, net) == value {
                    return Ok(false);
                }
                crate::wirenum::set(prj, net, value, true);
                return Ok(true);
            }
            if column == 6 && !value.is_empty() && prj.cable(value).is_none() {
                return Err(tr_fmt!("Unknown cable {}", value));
            }
            let mut changed = false;
            // The cable and core shown may be those of the core rows alone (plan 2.29, PR 3b): the rows
            // that carry the connections of the net on another value are freed, and wires without a cable
            // take what the rows showed (`taken`); the cores go onto the rows (`line::assign`). A row that
            // has the value stays.
            let mut taken = (String::new(), String::new());
            // The core each wire of the net shows (plan 2.29 PR 3b-2: on the rows), before the rows are freed.
            let mut shows: std::collections::HashMap<u64, String> = std::collections::HashMap::new();
            if matches!(column, 6 | 7) {
                let cables: std::collections::BTreeSet<String> = net.wires.iter().filter_map(|&(pi, id)| prj.pages[pi].wires.iter().find(|w| w.id == id)).map(|w| w.cable.clone()).filter(|c| !c.is_empty()).collect();
                for cable in cables {
                    shows.extend(crate::line::cores_of(prj, &cable).into_iter().filter(|c| net.wires.contains(&(c.0, c.1))).map(|c| (c.1, c.2)));
                }
            }
            if matches!(column, 6 | 7) {
                let pins: std::collections::HashSet<(u64, usize)> = net.pins.iter().map(|p| (prj.pages[p.page].symbols[p.sym].id, p.pin)).collect();
                let mut shown: Vec<(String, String)> = Vec::new();
                for c in &mut prj.cables {
                    for r in c.core_rows.iter_mut().filter(|r| r.connection.is_some_and(|k| k.ends().iter().all(|e| pins.contains(e)))) {
                        shown.push((c.tag.clone(), r.name.clone()));
                        let held = if column == 6 { &c.tag } else { &r.name };
                        if held != value {
                            r.connection = None;
                            changed = true;
                        }
                    }
                }
                if let Some((cable, core)) = shown.first() {
                    // The core only where the net is the one connection of the row.
                    taken = (cable.clone(), if shown.len() == 1 && net.pins.len() == 2 { core.clone() } else { String::new() });
                }
            }
            // The cable and core after the edit of what has `cable` and `core`, on a wire without a cable (`bare`) or with one.
            let given = |bare: bool, cable: &str, core: &str| -> (String, String) {
                let (cable, core) = match bare && cable.is_empty() {
                    true => (taken.0.as_str(), if core.is_empty() { taken.1.as_str() } else { core }),
                    false => (cable, core),
                };
                let (cable, core) = match (column, value) {
                    (6, "") => ("", ""),
                    (6, _) => (value, core),
                    _ => (cable, value),
                };
                (cable.to_string(), core.to_string())
            };
            // The points placed by hand on the lines that give the value give the new one; the
            // cable and core go onto the wire under every point, so all of them take those.
            for &(pi, line) in net.wires.iter().filter(|_| matches!(column, 4..=7)) {
                let pg = &mut prj.pages[pi];
                let Some(w) = pg.wires.iter().find(|w| w.id == line) else { continue };
                for c in pg.conn_defs.iter_mut().filter(|c| c.line == line && !c.hidden && !c.number_only && c.lies_on(w)) {
                    if matches!(column, 6 | 7) {
                        let (cable, core) = given(w.cable.is_empty(), &c.cable, &c.core);
                        if c.cable != cable {
                            c.set_cable(cable);
                            changed = true;
                        }
                        if c.core != core {
                            c.core = core;
                            changed = true;
                        }
                        continue;
                    }
                    let now = if column == 4 { &mut c.color } else { &mut c.cross_section };
                    if !now.is_empty() && now != value {
                        *now = value.to_string();
                        changed = true;
                    }
                }
            }
            let mut cores = Vec::new();
            for (pi, wid) in &net.wires {
                let Some(w) = prj.pages[*pi].wires.iter_mut().find(|w| w.id == *wid) else { continue };
                if matches!(column, 6 | 7) {
                    // A wire whose core is on its row (plan 2.29 PR 3b-2) has the core the rows showed.
                    let own = shows.get(wid).cloned().unwrap_or_else(|| w.core.clone());
                    let (cable, core) = given(true, &w.cable, &own);
                    let moved = w.cable != cable;
                    if moved {
                        w.set_cable(cable);
                        changed = true;
                    }
                    if moved || own != core {
                        cores.push((*pi, *wid, core));
                    }
                    continue;
                }
                let field = match column {
                    4 => &mut w.color,
                    5 => &mut w.cross_section,
                    _ => &mut w.wire_type,
                };
                if field != value {
                    *field = value.to_string();
                    changed = true;
                }
            }
            if !cores.is_empty() {
                changed |= crate::line::assign(prj, &cores);
            }
            return Ok(changed);
        }
        TableKind::Terminals => {
            let id: u64 = key.parse().map_err(|_| tr_fmt!("No terminal {}", key))?;
            let symbols = prj.symbol_table();
            let at = prj.pages.iter().enumerate().find_map(|(pi, pg)| pg.symbols.iter().position(|s| s.id == id).map(|si| (pi, si)));
            let Some((pi, si)) = at.filter(|&(pi, si)| symbols.get(&prj.pages[pi].symbols[si].sym).map(|d| d.func) == Some(Func::Terminal)) else {
                return Err(tr_fmt!("No terminal {}", key));
            };
            if column == 1 {
                return set_terminal_key(prj, pi, si, value);
            }
            if column == 0 {
                crate::strips::check_strip_change(prj, pi, si, value)?;
            }
            let s = &mut prj.pages[pi].symbols[si];
            let text = if column == 2 { value.replace("\\n", "\n") } else { value.to_string() };
            let current = match column {
                0 => &s.tag,
                1 => &s.label,
                _ => &s.function_text,
            };
            if *current == text {
                return Ok(false);
            }
            match column {
                0 => s.set_tag(text),
                1 => s.label = text,
                _ => s.function_text = text,
            }
        }
        TableKind::Cables => {
            let id: u64 = key.parse().map_err(|_| tr_fmt!("No cable {}", key))?;
            let Some(i) = prj.cables.iter().position(|c| c.id == id) else { return Err(tr_fmt!("No cable {}", key)) };
            if column == 0 {
                return crate::ops::rename_project_cable(prj,id,value);
            }
            let c = &mut prj.cables[i];
            return Ok(match column {
                1 => set_text(&mut c.cable_type, value),
                2 => set_text(&mut c.cores, value),
                3 => set_text(&mut c.cross_section, value),
                4 => {
                    let v = amount(name, value)?;
                    let changed = (c.length - v).abs() > f32::EPSILON;
                    c.length = v;
                    changed
                }
                5 => set_text(&mut c.part, value),
                _ => set_text(&mut c.description, value),
            });
        }
        TableKind::Plugs | TableKind::Plc => {
            if kind==TableKind::Plc && key.contains(':') {
                let (id,index)=key.split_once(':').unwrap();
                let id=id.parse().map_err(|_|tr_fmt!("No connection point {}",key))?;
                let index=index.parse().map_err(|_|tr_fmt!("No connection point {}",key))?;
                let field=match column {1=>"address",3=>"comment",7=>"data_type",8=>"symbol",_=>return Ok(false)};
                return crate::plc::channels::set(prj,id,index,field,&value.replace("\\n","\n"));
            }
            let id: u64 = key.parse().map_err(|_| tr_fmt!("No connection point {}", key))?;
            let Some((pi, si)) = symbol_at(prj, id) else { return Err(tr_fmt!("No connection point {}", key)) };
            if prj.pages[pi].locked {
                return Err(locked_error(prj, [prj.pages[pi].id]));
            }
            if kind == TableKind::Plc && column == 8 {
                let s = &prj.pages[pi].symbols[si];
                if s.own(prj, "plc.symbolic").unwrap_or_default() == value {
                    return Ok(false);
                }
                crate::properties::put(prj, &crate::properties::Object::Function(id), "plc.symbolic", value);
                return Ok(true);
            }
            let s = &mut prj.pages[pi].symbols[si];
            return Ok(if column == 1 { set_text(&mut s.label, value) } else { set_text(&mut s.function_text, &value.replace("\\n", "\n")) });
        }
        TableKind::Pages => {
            let id: u64 = key.parse().map_err(|_| tr_fmt!("No page {}", key))?;
            let Some(pg) = prj.pages.iter_mut().find(|p| p.id == id) else { return Err(tr_fmt!("No page {}", key)) };
            if pg.locked {
                let id = pg.id;
                return Err(locked_error(prj, [id]));
            }
            return Ok(if column == 0 { set_text(&mut pg.name, value) } else { set_text(&mut pg.description, value) });
        }
        TableKind::Parts => {
            let (lang, currency) = (prj.languages.source.clone(), crate::parts::currency(prj));
            let Some(part) = crate::parts::part_to_edit(prj, key) else { return Err(tr_fmt!("No part {}", key)) };
            return Ok(match column {
                // In the language and the currency the table shows (roadmap 4.4).
                1 => {
                    let changed = part.description_in(&lang) != value;
                    part.set_description_in(&lang, value);
                    changed
                }
                2 => set_text(&mut part.manufacturer, value),
                3 => set_text(&mut part.supplier, value),
                4 => set_text(&mut part.order_number, value),
                5 => {
                    let v = amount(name, value)?;
                    let currency = if currency.is_empty() { part.currency.clone() } else { currency };
                    let changed = (part.price_in(&currency).unwrap_or_default().price - v).abs() > f32::EPSILON;
                    part.set_price_in(&currency, v);
                    changed
                }
                // Rated voltage and current as the sizing reads them ("400 V AC", "16 A").
                6 => {
                    crate::sizing::check_rating("part.voltage", value)?;
                    set_text(&mut part.voltage, value.trim())
                }
                7 => {
                    crate::sizing::check_rating("part.current", value)?;
                    set_text(&mut part.current, value.trim())
                }
                9 => set_text(&mut part.type_number, value),
                10 => set_text(&mut part.power, value.trim()),
                11 => set_amount(&mut part.width, amount(name, value)?),
                12 => set_amount(&mut part.height, amount(name, value)?),
                13 => set_amount(&mut part.depth, amount(name, value)?),
                14 => set_amount(&mut part.weight, amount(name, value)?),
                15 => set_text(&mut part.erp_number, value.trim()),
                16 => set_text(&mut part.pdm_number, value.trim()),
                _ => return Err(tr_fmt!("Unknown column: {}", column)),
            });
        }
        TableKind::Inspection => {
            let nl = Netlist::build(prj, true);
            if !crate::electrical::feeds(prj, &nl).iter().any(|f| f.device == key) {
                return Err(tr_fmt!("No circuit {}", key));
            }
            let Some(field) = crate::inspection::Field::from_key(c.name) else { return Err(tr_fmt!("Unknown column: {}", column)) };
            return crate::inspection::set(prj, key, field, value);
        }
        TableKind::InspectionData => {
            let Some(rest) = key.strip_prefix("source.") else { return crate::inspection::set_header(prj, key, value) };
            let field = rest.rsplit_once('.').and_then(|(d, f)| crate::inspection::SourceField::from_key(f).map(|f| (d, f)));
            let Some((device, field)) = field.filter(|(d, _)| crate::inspection::sources(prj).iter().any(|s| s.device == *d)) else { return Err(tr_fmt!("Row {} not found", key)) };
            return crate::inspection::set_source(prj, device, field, value);
        }
    }
    Ok(true)
}

/// The terminal column holds the key of a terminal (`3`, or `3@2` on a level set on its
/// symbol), changed by [`crate::panel::set_terminal_key`]: designation, level, jumper and order
/// in one step, refused as a whole, and a placed strip refitted to its blocks.
fn set_terminal_key(prj: &mut Project, pi: usize, si: usize, value: &str) -> Result<bool, String> {
    let s = &prj.pages[pi].symbols[si];
    let (tag, id) = (s.tag.clone(), s.id);
    crate::panel::set_terminal_key(prj, &tag, id, value)
}

/// Sets property `key` of `obj` as [`crate::properties::set`] does, the way every front end
/// does it (`set_properties`, the property table of the editor), next to the terminals
/// table, which takes the same step. Of a terminal symbol the number is its key (`3`,
/// `3@2`; a bare number of a terminal with a level of its own takes it back to 1) and the
/// label its designation (a level of its own stays); a change that touches its level goes
/// through [`crate::panel::set_terminal_key`], checked and refitted, and any other number
/// or designation of a terminal leaves a placed strip fitted to its blocks too. A further
/// placement of a terminal changes the terminal.
pub fn set_property(prj: &mut Project, obj: &crate::properties::Object, key: &str, value: &str) -> Result<(), String> {
    if let (crate::properties::Object::Function(id), "terminal.number" | "function.label") = (obj, key) {
        let id = prj.editable_function(*id)?;
        let symbols = prj.symbol_table();
        let terminal = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id).filter(|s| symbols.get(&s.sym).is_some_and(|d| s.func(&d) == Func::Terminal));
        if let Some(s) = terminal {
            let (tag, own, value) = (s.tag.clone(), s.own_level(), value.trim());
            let keyed = crate::strips::parse_key(value).1.is_some();
            let key_of = match key {
                "terminal.number" if keyed || own.is_some() => Some(value.to_string()),
                "function.label" if keyed => Some(value.to_string()),
                "function.label" if own.is_some() => Some(crate::strips::key_of(value, own)),
                _ => None,
            };
            return match key_of {
                Some(k) => crate::panel::set_terminal_key(prj, &tag, id, &k).map(|_| ()),
                None => crate::panel::refitting(prj, &tag, |prj| crate::properties::set(prj, obj, key, value)),
            };
        }
    }
    crate::properties::set(prj, obj, key, value)
}

/// The locked pages a terminal is on (the check needs the page; done here so `set` stays one match).
fn terminal_locked(prj: &Project, key: &str) -> Option<String> {
    let id = key.parse::<u64>().ok()?;
    let released = crate::model::released::Refusal::of(prj, prj.pages.iter().filter(|pg| pg.symbols.iter().any(|s| s.id == id)).map(|pg| pg.id));
    (!released.is_empty()).then(|| released.refuse())
}

/// Changes one cell (refusing rows on released pages). Returns whether something
/// changed. `open` must be the connections of the project before the change.
pub fn set_cell(prj: &mut Project, open: &Netlist, kind: TableKind, key: &str, column: usize, value: &str, units: &ViewUnits) -> Result<bool, String> {
    if let Some(index) = column.checked_sub(kind.columns().len()) {
        return registry::set_property_cell(prj, kind, key, index, value, units);
    }
    if kind == TableKind::Terminals {
        if let Some(problem) = terminal_locked(prj, key) {
            return Err(problem);
        }
    }
    set(prj, open, kind, key, column, value)
}

/// A cell as a file has it: a line break as `\n`, without the characters a workbook cannot hold.
fn exported(cell: &str) -> String {
    cell.chars().filter(|c| matches!(c, '\n' | '\t') || *c >= ' ').collect::<String>().replace('\n', "\\n")
}

/// The table as a file has it: `Key` and the English column names, then the rows; a
/// property column is headed by its key (names are free and may repeat).
fn exported_rows(prj: &Project, kind: TableKind, rows: &[Row]) -> Vec<Vec<String>> {
    let columns = kind.columns().iter().map(|c| c.name.to_string());
    let header = std::iter::once("Key".to_string()).chain(columns).chain(property_columns(prj, kind, &ViewUnits::new()).into_iter().map(|c| c.key)).collect();
    std::iter::once(header).chain(rows.iter().map(|r| std::iter::once(&r.key).chain(&r.cells).map(|c| exported(c)).collect())).collect()
}

/// Rows of cells as CSV, `;` separated.
pub fn csv(rows: &[Vec<String>]) -> String {
    rows.iter().map(|r| r.iter().map(|c| crate::parts::csv_escape(c)).collect::<Vec<_>>().join(";") + "\n").collect()
}

/// The table as CSV, `;` separated.
pub fn to_csv(prj: &Project, kind: TableKind, rows: &[Row]) -> String {
    csv(&exported_rows(prj, kind, rows))
}

/// The table as an Excel workbook of one sheet.
pub fn to_xlsx(prj: &Project, kind: TableKind, rows: &[Row]) -> Vec<u8> {
    xlsx::write_exact(&[(kind.title().to_string(), exported_rows(prj, kind, rows))])
}

/// Applies a file written by [`to_csv`] or [`to_xlsx`] (and changed in a spreadsheet), told
/// apart by its content, as [`apply_csv`] does.
///
/// `keeps` tells of a changed cell why it may not take the value the file has ([`ReadOnly::entry`] of a working
/// section); those cells are left out, and so are new rows it tells of.
///
/// [`ReadOnly::entry`]: crate::collab::ReadOnly::entry
pub fn apply_file(prj: &mut Project, nl: &Netlist, open: &Netlist, kind: TableKind, bytes: &[u8], keeps: &Keeps) -> Result<Imported, String> {
    if bytes.starts_with(b"PK") {
        let rows = table_sheet(prj, kind, xlsx::read_cells(bytes)?)?;
        return apply_rows(prj, nl, open, kind, &rows, true, keeps);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| tr("Neither an Excel workbook (.xlsx) nor a CSV file in UTF-8").to_string())?;
    apply_rows(prj, nl, open, kind, &csv_cells(text), false, keeps)
}

/// Why the cell of a row in a column may not get a value, in the project as it is then.
pub type Keeps<'a> = dyn Fn(&Project, &Row, usize, &str) -> Option<String> + 'a;

/// What a file ([`apply_file`]) or a replacement ([`replace`]) changed in a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Imported {
    /// The number of changed cells.
    pub changed: usize,
    /// The designations of the new objects ([`creates`]).
    pub created: Vec<String>,
    /// The problems of single rows.
    pub problems: Vec<String>,
    /// The number of cells and new rows left out because they may not change, and why the first of them may not.
    pub kept: Option<(usize, String)>,
}

fn is_key(cell: Option<&Cell>) -> bool {
    matches!(cell, Some(Cell::Text(h)) if h.trim().eq_ignore_ascii_case("Key"))
}

/// The rows of the sheet that holds the table `kind`, whichever place it has in the workbook:
/// it starts with the key column and has the most columns of the table.
fn table_sheet(prj: &Project, kind: TableKind, sheets: Vec<xlsx::Sheet<Cell>>) -> Result<Vec<Vec<Cell>>, String> {
    if sheets.is_empty() {
        return Err(tr("The workbook has no sheet").to_string());
    }
    let mut best: Option<(usize, Vec<Vec<Cell>>)> = None;
    for (_, mut rows) in sheets {
        rows.retain(|r| r.iter().any(|c| *c != Cell::Text(String::new())));
        let Some(header) = rows.first().filter(|h| is_key(h.first())) else { continue };
        let known = header.iter().filter(|c| matches!(c, Cell::Text(h) if column_index(prj, kind, h).is_some())).count();
        if best.as_ref().is_none_or(|(most, _)| known > *most) {
            best = Some((known, rows));
        }
    }
    best.map(|(_, rows)| rows).ok_or_else(|| tr("The first column must be Key").to_string())
}

/// Applies a CSV written by [`to_csv`] (and changed in a spreadsheet): every editable
/// cell that differs is set. Rows are found by their key; a row without one, or with the key of
/// another row and a designation of its own (a copied row), makes a new device, cable, page or part
/// ([`creates`]). Returns the number of changed cells and new objects and the problems of single rows.
pub fn apply_csv(prj: &mut Project, nl: &Netlist, open: &Netlist, kind: TableKind, text: &str) -> Result<(usize, Vec<String>), String> {
    let done = apply_rows(prj, nl, open, kind, &csv_cells(text), false, &|_, _, _, _| None)?;
    Ok((done.changed + done.created.len(), done.problems))
}

fn csv_cells(text: &str) -> Vec<Vec<Cell>> {
    crate::parts::parse_csv(text.trim_start_matches('\u{feff}')).into_iter().map(|r| r.into_iter().map(Cell::Text).collect()).collect()
}

/// `cleared`: the cells a row ends before are empty (a workbook leaves them out), not missing.
fn apply_rows(prj: &mut Project, nl: &Netlist, open: &Netlist, kind: TableKind, records: &[Vec<Cell>], cleared: bool, keeps: &Keeps) -> Result<Imported, String> {
    let Some((header, data)) = records.split_first() else { return Err(tr("The file is empty").to_string()) };
    if !is_key(header.first()) {
        return Err(tr("The first column must be Key").to_string());
    }
    let shown = |c: &Cell| match c {
        Cell::Text(v) | Cell::Error(v) | Cell::Formula(v) => v.trim().to_string(),
    };
    // In the order of the table, whatever the file has: a cable before its core.
    let mut columns: Vec<(usize, usize)> = header.iter().enumerate().skip(1).filter_map(|(i, h)| Some((i, column_index(prj, kind, &shown(h))?))).collect();
    columns.sort_by_key(|(_, c)| *c);
    let current = rows_in(prj, nl, open, kind, &ViewUnits::new());
    // Of two rows with one key the first is the one found.
    let by_key: HashMap<&str, &Row> = current.iter().rev().map(|x| (x.key.trim(), x)).collect();
    let empty = Cell::Text(String::new());
    let built_in = kind.columns().len();
    let mut problems = Vec::new();
    let designation = columns.iter().find(|(_, c)| *c == 0).map(|(i, _)| *i).filter(|_| creates(kind));
    let own = |r: &Vec<Cell>| designation.and_then(|i| r.get(i)).map(shown).unwrap_or_default();
    // The key of each row that stands for its object: of several the one with its designation, else the first.
    let mut stands: HashMap<String, usize> = HashMap::new();
    for (i, r) in data.iter().enumerate() {
        let Some(key) = r.first().map(shown).filter(|k| !k.is_empty()) else { continue };
        let is_own = |r: &Vec<Cell>| by_key.get(key.as_str()).and_then(|x| x.cells.first()).is_some_and(|c| exported(c).trim() == own(r));
        match stands.get(&key) {
            Some(&at) if is_own(&data[at]) || !is_own(r) => {}
            _ => drop(stands.insert(key, i)),
        }
    }
    let mut new = Vec::new();
    // Device renames last, so that the other cells still find the device by its key.
    let (mut edits, mut renames) = (Vec::new(), Vec::new());
    for (at, r) in data.iter().enumerate() {
        let key = r.first().map(shown).unwrap_or_default();
        let copied = stands.get(&key).is_some_and(|i| *i != at) && !own(r).is_empty() && own(r) != own(&data[stands[&key]]);
        if key.is_empty() || copied {
            // Added in the spreadsheet.
            if designation.is_some() && r.iter().skip(1).any(|c| !shown(c).is_empty()) {
                new.push(at);
            } else {
                // Told by its first texts, as the lines of a file need not be those of the sheet.
                let texts: Vec<String> = r.iter().map(shown).filter(|v| !v.is_empty()).take(4).collect();
                if !texts.is_empty() {
                    problems.push(tr_fmt!("Row without a key not taken: {}", texts.join(", ")));
                }
            }
            continue;
        }
        let Some(row) = by_key.get(key.as_str()).copied() else {
            problems.push(tr_fmt!("Row {} not found", key));
            continue;
        };
        let key = &row.key;
        for (i, c) in &columns {
            let Some(entered) = r.get(*i).or(cleared.then_some(&empty)) else { continue };
            let value = &shown(entered);
            // As exported: a text with a space at its end or a `\n` of its own is no change.
            if (*c < built_in && !kind.columns()[*c].editable) || row.cells.get(*c).is_none_or(|cell| exported(cell).trim() == exported(value).trim()) {
                continue;
            }
            if c.checked_sub(built_in).is_some_and(|c| registry::shows_property(prj, kind, key, c, value)) {
                continue;
            }
            if !matches!(entered, Cell::Text(_)) {
                problems.push(tr_fmt!("{}: column {} holds a formula without a value: {}", key, shown(&header[*i]), value));
                continue;
            }
            let last = kind == TableKind::Devices && *c == 0;
            if last { &mut renames } else { &mut edits }.push(Edit { row, name: key, column: *c, value: value.clone() });
        }
    }
    edits.extend(renames);
    let (mut done, _) = set_open(prj, open, kind, &edits, &ViewUnits::new(), keeps);
    problems.append(&mut done.problems);
    // The new objects last: they can take a designation a rename has set free.
    let mut made: HashMap<usize, String> = HashMap::new();
    for at in new {
        let name = own(&data[at]);
        let cell = |c: usize| columns.iter().find(|(_, x)| *x == c).and_then(|(i, _)| data[at].get(*i)).map(shown).unwrap_or_default();
        // A page comes after the one of the row before it.
        let after = data[..at].iter().rev().find_map(|r| r.first().map(shown).filter(|k| !k.is_empty()));
        let row = Row { key: name.clone(), cells: vec![name.clone()], target: None, locked: false };
        // It takes the structure of that page: where that may not change, nothing new comes either.
        let asked = after.as_deref().filter(|_| kind == TableKind::Pages).and_then(|k| by_key.get(k).copied()).unwrap_or(&row);
        if let Some(why) = keeps(prj, asked, 0, &name) {
            done.kept.get_or_insert((0, why)).0 += 1;
            continue;
        }
        // Several new rows one after the other keep their order.
        let last = (0..at).rev().find_map(|i| made.get(&i).cloned().or_else(|| data[i].first().map(shown).filter(|k| !k.is_empty())));
        let key = match create(prj, kind, &name, &cell, last.as_deref()) {
            Ok(key) => key,
            Err(e) => {
                problems.push(e);
                continue;
            }
        };
        for (i, c) in &columns {
            let Some(entered) = data[at].get(*i) else { continue };
            let value = shown(entered);
            if *c == 0 || value.is_empty() || *c < built_in && !kind.columns()[*c].editable {
                continue;
            }
            if !matches!(entered, Cell::Text(_)) {
                problems.push(tr_fmt!("{}: column {} holds a formula without a value: {}", name, shown(&header[*i]), value));
            } else if let Err(e) = set_cell(prj, open, kind, &key, *c, &value, &ViewUnits::new()) {
                problems.push(format!("{name}: {e}"));
            }
        }
        made.insert(at, key);
        done.created.push(name);
    }
    Ok(Imported { problems, ..done })
}

/// A cell to change; `name`: the row in a problem.
struct Edit<'a> {
    row: &'a Row,
    name: &'a str,
    column: usize,
    value: String,
}

/// Makes the changes `edits` but those `keeps` tells of, with the released pages of the rows refused.
fn set_open(prj: &mut Project, open: &Netlist, kind: TableKind, edits: &[Edit], units: &ViewUnits, keeps: &Keeps) -> (Imported, crate::model::released::Refusal) {
    let (mut done, mut refused) = (Imported::default(), crate::model::released::Refusal::default());
    let ask = |prj: &Project, e: &Edit| keeps(prj, e.row, e.column, e.value.trim());
    // A core given to a connection is not free for the next one, so these are asked in turn; all others before anything changes.
    let in_turn = kind == TableKind::Connections;
    let asked: Vec<Option<String>> = edits.iter().map(|e| if in_turn { None } else { ask(prj, e) }).collect();
    // A core is one of its cable, a designation one in its strip: it is not entered into the one that stays.
    let (whole, part) = match kind {
        TableKind::Connections => (6, 7),
        TableKind::Terminals => (0, 1),
        _ => (usize::MAX, usize::MAX),
    };
    let mut stays: HashMap<&str, String> = HashMap::new();
    for (e, why) in edits.iter().zip(asked) {
        let why = why.or_else(|| stays.get(e.row.key.as_str()).filter(|_| e.column == part).cloned()).or_else(|| if in_turn { ask(prj, e) } else { None });
        if let Some(why) = why {
            if e.column == whole {
                stays.insert(&e.row.key, why.clone());
            }
            done.kept.get_or_insert((0, why)).0 += 1;
            continue;
        }
        match set_cell(prj, open, kind, &e.row.key, e.column, &e.value, units) {
            Ok(true) => done.changed += 1,
            Ok(false) => {}
            Err(problem) => {
                if let Some(refusal) = crate::model::released::take(&problem) {
                    refused.merge(refusal);
                }
                done.problems.push(format!("{}: {problem}", e.name));
            }
        }
    }
    (done, refused)
}

/// Whether a new row of the table makes a new object: a device without a symbol, a cable, a page or a part.
pub fn creates(kind: TableKind) -> bool {
    matches!(kind, TableKind::Devices | TableKind::Cables | TableKind::Pages | TableKind::Parts)
}

/// Makes the object of a new row named `name` and returns its key; `cell` gives the text of a column of the row, `after`
/// is the key of the row before it. Refuses, saying why, a designation that is empty, taken or none.
fn create(prj: &mut Project, kind: TableKind, name: &str, cell: &dyn Fn(usize) -> String, after: Option<&str>) -> Result<String, String> {
    if name.is_empty() {
        return Err(tr_fmt!("A new row needs a value in the column {}", tr(kind.columns()[0].name)));
    }
    match kind {
        TableKind::Devices => {
            crate::ops::check_tag_in(&prj.structures.notation, name)?;
            if prj.all_tags().iter().any(|t| t == name) || prj.unplaced_tags().any(|t| t == name) {
                return Err(tr_fmt!("Device {} already exists", name));
            }
            prj.devices.entry(name.to_string()).or_default();
            Ok(name.to_string())
        }
        TableKind::Cables => {
            crate::ops::check_tag_in(&prj.structures.notation, name)?;
            if prj.cable(name).is_some() || prj.all_tags().iter().any(|t| t == name) {
                return Err(tr_fmt!("{} exists already", name));
            }
            let id = prj.new_id();
            prj.cables.push(Cable { id, tag: name.to_string(), ..Default::default() });
            Ok(id.to_string())
        }
        TableKind::Pages => {
            let of_kind = cell(2);
            let kinds = [PageKind::Schematic, PageKind::Overview, PageKind::Graphic, PageKind::Cover, PageKind::Document];
            let page_kind = match kinds.into_iter().find(|k| k.label() == of_kind) {
                Some(k) => k,
                None if of_kind.is_empty() => PageKind::Schematic,
                None => return Err(tr_fmt!("{}: a new row cannot make a page of the type {}", name, of_kind)),
            };
            let before = after.and_then(|key| key.parse::<u64>().ok()).and_then(|id| prj.pages.iter().position(|p| p.id == id));
            let at = before.map_or(prj.pages.len(), |i| i + 1);
            // The structure of the page before it, as a page added in the editor beside it.
            let mut page = Page::new(0, name, "", page_kind);
            if let Some(like) = before.map(|i| &prj.pages[i]) {
                (page.assignment, page.function, page.installation, page.location, page.product) = (like.assignment.clone(), like.function.clone(), like.installation.clone(), like.location.clone(), like.product.clone());
                page.designation = like.designation.clone();
            }
            if crate::sections::name_taken(prj, name, &page) {
                return Err(tr_fmt!("Page {} already exists", name));
            }
            page.id = prj.new_id();
            let id = page.id;
            crate::ops::insert_page(prj, at, page);
            Ok(id.to_string())
        }
        TableKind::Parts => {
            if prj.parts.iter().any(|p| p.number == name) {
                return Err(tr_fmt!("Part {} exists already", name));
            }
            prj.parts.push(Part { number: name.to_string(), ..Default::default() });
            Ok(name.to_string())
        }
        _ => Err(tr_fmt!("Row {} not found", name)),
    }
}

/// Rows whose cells contain `filter` (case-insensitive; empty: all rows).
pub fn matches(row: &Row, filter: &str) -> bool {
    let f = filter.trim().to_lowercase();
    f.is_empty() || row.key.to_lowercase() == f || row.cells.iter().any(|c| c.to_lowercase().contains(&f))
}

/// Replaces `find` by `replace` in column `column` of the given rows, without the cells `keeps`
/// tells of. Returns what changed and the released pages of the rows it refused
/// (all of them, so that one revision can take every row).
/// An empty `find` sets the whole cell (fill).
#[allow(clippy::too_many_arguments)]
pub fn replace(prj: &mut Project, open: &Netlist, kind: TableKind, rows: &[Row], column: usize, find: &str, replace: &str, units: &ViewUnits, keeps: &Keeps) -> (Imported, crate::model::released::Refusal) {
    let new = |cell: &str| if find.is_empty() { Some(replace.to_string()) } else { cell.contains(find).then(|| cell.replace(find, replace)) };
    let edits: Vec<Edit> = rows.iter().filter_map(|row| Some(Edit { row, name: row.cells.first()?, column, value: new(row.cells.get(column)?)? })).collect();
    set_open(prj, open, kind, &edits, units, keeps)
}

#[cfg(test)]
mod tests;
