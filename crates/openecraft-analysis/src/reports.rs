//! The built-in report tables (device list, BOM, terminal diagram, ...) as registry
//! entries. The derived data they read is [`openecraft_core::analysis::Analysis`], the project
//! checks are in [`crate::checks`].

use openecraft_core::production::SheetExt;
use openecraft_core::manufacturing::bars::CopperBarExt;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_core::ext::{ReadsFn, Registry, Report, ReportSteps, StampFn};
use openecraft_core::report_queries::{Area, Reader};
use openecraft_core::index::Index;
use openecraft_core::panel::{self, OpenWire, RoutedWire};
use openecraft_core::model::*;
use openecraft_core::netlist::{pin_designation, Connection, Net, Netlist, PinRef};
use openecraft_core::params::Text;
use openecraft_core::symbols::Func;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};

pub(crate) use fluid_reports::tubing_cells;
use connections::connection_list;
use terminals::terminal_diagram;

mod connections;
mod diagrams;
mod device_list;
pub(crate) mod electrical_reports;
mod fluid_reports;
mod inventory;
mod kept;
mod overviews;
mod structure_overview;
mod terminals;
mod totals;

pub use openecraft_core::analysis::Analysis;
pub use openecraft_core::issue::{Issue, Severity};
pub use openecraft_core::table::Table;

/// The table of a built-in report: that of its definition ([`crate::report_def::shipped`]).
pub fn table(prj: &Project, an: &Analysis, kind: ReportKind) -> Table {
    let table = crate::report_def::run_with(prj, an, &crate::report_def::shipped(kind), steps()).unwrap_or_else(crate::report_def::error_table);
    cable_lengths(prj, kind, table)
}

/// The code steps of the built-in reports by the names of the reports: the functions of those whose
/// definition is only its step. They declare the reads of [`reads`]; one that is not in it reads everything.
pub fn steps() -> &'static ReportSteps {
    static STEPS: OnceLock<ReportSteps> = OnceLock::new();
    STEPS.get_or_init(|| {
        let mut reg = Registry::default();
        for k in ReportKind::ALL.into_iter().filter(|k| crate::report_def::shipped(*k).is_step()) {
            let title = Text::Borrowed(k.title_key());
            let (areas, run) = reads(k).unwrap_or_else(|| panic!("{k:?} declares what it reads"));
            reg.report_step_reads(k.name(), title, &areas, move |rd, _| run(rd));
        }
        let mut steps = reg.report_steps;
        for s in &mut steps {
            // On the project itself: a reader would copy the areas first.
            let k = ReportId::new(&s.name).builtin().expect("named by its report");
            s.run = Arc::new(move |prj, an, _| Ok(step_table(prj, an, k)));
        }
        steps.into_iter().map(|s| (s.name.clone(), s)).collect()
    })
}

/// The table a code step of [`steps`] makes.
pub(crate) fn step_table(prj: &Project, an: &Analysis, kind: ReportKind) -> Table {
    let (idx, netlist, open, conns) = (&an.index, &an.netlist, &an.open, &an.connections);
    match kind {
        ReportKind::TableOfContents => toc(prj),
        ReportKind::DeviceList => device_list::device_list(prj, idx, &openecraft_core::tables::ViewUnits::new()),
        ReportKind::BillOfMaterials => bom(prj, idx, an, &an.ends),
        ReportKind::TerminalDiagram => terminal_diagram(prj, netlist, open, conns),
        ReportKind::PlugDiagram => plug_diagram(prj, netlist, open),
        ReportKind::ConnectionList => connection_list(prj, netlist, open, conns),
        ReportKind::RevisionOverview => revision_overview(prj),
        ReportKind::PotentialList => potential_list(prj, netlist),
        ReportKind::PanelWiring => panel_wiring(prj, &an.wiring, &an.open_wires),
        ReportKind::CableOverview => cable_overview(prj, conns),
        ReportKind::CableDiagram => cable_diagram(prj, conns),
        ReportKind::CableSizing => cable_sizing(prj, conns),
        ReportKind::HarnessData => harness_data(prj, an, &an.ends),
        ReportKind::DuctFill => duct_fill_report(prj, &an.duct_fill),
        ReportKind::PanelLegend => diagrams::panel_legend(prj, idx),
        ReportKind::DrillingPattern => drilling_pattern(prj),
        ReportKind::CutoutLegend => cutout_legend(prj),
        ReportKind::Climate => climate_report(prj),
        ReportKind::TemperatureRise => openecraft_core::climate::rise::table(prj),
        ReportKind::Marking => marking_report(&openecraft_core::marking::markers(prj, idx, conns)),
        ReportKind::HoseList => hose_list(prj, open, &an.routing),
        ReportKind::FluidNetlist => fluid_reports::netlist(prj, open),
        ReportKind::HoseConfiguration => fluid_reports::configuration(prj, open, &an.routing),
        ReportKind::FluidDeviceGroups => fluid_reports::groups(prj, idx),
        ReportKind::ElectroFluid => fluid_reports::electro_fluid(prj, idx),
        ReportKind::ShortCircuit => electrical_reports::short_circuit(prj, netlist, conns),
        ReportKind::Selectivity => electrical_reports::selectivity(prj, netlist, conns),
        ReportKind::FieldRouting => field_routing(prj, &an.field),
        ReportKind::Bonding => bonding_list(prj),
        ReportKind::RackElevation => rack_elevation(prj),
        ReportKind::PvStrings => pv_strings(prj),
        ReportKind::InstallationCircuits => installation_circuits(prj, netlist, conns, &an.routing),
        ReportKind::Lighting => openecraft_core::lighting::report::table(prj),
        ReportKind::StructureOverview => structure_overview::structure_overview(prj),
        ReportKind::CableTotals => totals::cable_totals(prj),
        ReportKind::DuctsRailsTotals => totals::ducts_rails_totals(prj),
        ReportKind::BoardOverview => electrical_reports::board_overview(prj, netlist, conns),
        ReportKind::CopperBars => copper_bars(prj),
        ReportKind::KnxDevices => knx_devices(prj),
        ReportKind::DevicePartsList => inventory::parts_list(prj, idx, an, &an.ends),
        ReportKind::PartCompanies => inventory::companies(prj, idx, an, &an.ends),
        ReportKind::PlugOverview => inventory::plug_overview(prj, netlist, open),
        ReportKind::SymbolOverview => inventory::symbol_overview(prj),
        ReportKind::FormsOverview => inventory::forms_overview(prj),
        ReportKind::FrameOverview => inventory::frame_overview(prj),
        ReportKind::OptionsOverview => inventory::options_overview(prj),
        ReportKind::ConnectionTracking => connection_tracking(prj, netlist, conns),
        ReportKind::AssemblyOverview => overviews::assembly_overview(prj, idx, an, &an.ends),
        ReportKind::PlcCardOverview => overviews::plc_card_overview(prj, idx),
        ReportKind::TitlePage => overviews::title_page(prj),
        ReportKind::PlacedMacros => overviews::placed_macros(prj),
        ReportKind::TerminalPoints => terminals::terminal_points(prj, netlist, open, conns),
        ReportKind::PlcAssignment
        | ReportKind::TubingList
        | ReportKind::PctLoops
        | ReportKind::TerminalConnections
        | ReportKind::PinConnections
        | ReportKind::DeviceConnections
        | ReportKind::CableConnections
        | ReportKind::TerminalStripOverview
        | ReportKind::TerminalLineup
        | ReportKind::RoutingList
        | ReportKind::BundleList
        | ReportKind::SafetyFunctions
        | ReportKind::Verification
        | ReportKind::Inspection
        | ReportKind::InspectionSummary
        | ReportKind::InspectionSources
        | ReportKind::LoadCalculation
        | ReportKind::PowerSupplyBudget
        | ReportKind::AssemblyRatings => unreachable!("{kind:?} runs from the formats of its definition"),
    }
}

/// The device list with the quantities of the defined properties in the units of
/// `units` (property key → unit symbol; the display unit of a definition by default).
pub fn device_list_in(prj: &Project, an: &Analysis, units: &openecraft_core::tables::ViewUnits) -> Table {
    device_list::device_list(prj, &an.index, units)
}

/// The reports of calculations that reckon with every terminal closed ([`openecraft_core::netlist::as_drawn`]).
fn calculates(k: ReportKind) -> bool {
    use ReportKind as K;
    matches!(k, K::ShortCircuit | K::Selectivity | K::LoadCalculation | K::PowerSupplyBudget | K::CableSizing | K::InstallationCircuits | K::BoardOverview)
}

/// `t` of a calculation ([`calculates`]) with a row that names the terminals drawn open, which it takes as closed.
fn name_closed_terminals(prj: &Project, k: ReportKind, mut t: Table) -> Table {
    let opened: Vec<String> = openecraft_core::netlist::opened_terminals(prj).map(|(_, s)| format!("{}:{}", s.tag, prj.terminal_key(s))).collect();
    if !calculates(k) || t.failed || opened.is_empty() || t.headers.is_empty() {
        return t;
    }
    // Before the rows that sum the others, which are the last ones.
    let at = t.rows.len() - t.sum_rows.min(t.rows.len());
    let mut row = vec![String::new(); t.headers.len()];
    row[0] = tr_fmt!("Calculated with these opened terminals closed: {}", opened.join(", "));
    t.rows.insert(at, row);
    t.targets.insert(at, openecraft_core::netlist::opened_terminals(prj).next().map(|(page, s)| (page, s.id)));
    if at < t.parts.len() {
        t.parts.insert(at, Vec::new());
    }
    if at <= t.depth.len() && t.tree_column.is_some() {
        t.depth.insert(at, 0);
    }
    t
}

/// The built-in reports as registry entries, in the order of the Reports menu.
pub fn builtin() -> Vec<Report> {
    ReportKind::ALL
        .into_iter()
        .map(|k| {
            // A shipped definition declares its reads as a project definition does.
            let def = crate::report_def::shipped(k);
            let step = steps().get(&def.code).and_then(|s| s.reads.clone());
            let (reads, areas, key) = crate::report_def::declared(&def, step);
            Report {
                name: k.name().into(),
                title: Text::Borrowed(k.title_key()),
                keywords: keywords(k).iter().map(|w| (*w).to_string()).collect(),
                run: Arc::new(move |prj, an| Ok(name_closed_terminals(prj, k, table(prj, an, k)))),
                reads: Some(match k {
                    ReportKind::CableConnections => Arc::new(move |rd: &Reader| Ok(cable_lengths(rd.project(&[Area::Rest]), k, reads(rd)?))),
                    _ if calculates(k) => Arc::new(move |rd: &Reader| Ok(name_closed_terminals(&rd.view(&[Area::Pages, Area::Rest]), k, reads(rd)?))),
                    _ => reads,
                }),
                // A property a report shows with the project information can show a setting through its format.
                stamp: areas.contains(&Area::Info).then(|| Arc::new(openecraft_core::settings::stamp) as Arc<StampFn>),
                areas,
                key: Some(key),
            }
        })
        .collect()
}

/// What the built-in reports with a code step ([`steps`]) read, with the areas their function takes from the
/// [`openecraft_core::report_queries::Reader`]. A function gets a [`Reader::view`] of its areas, so a
/// field it did not declare is empty and a test on the examples shows it.
fn reads(k: ReportKind) -> Option<(Vec<Area>, Arc<ReadsFn>)> {
    use Area::{Connections, DuctFill, Ends, Field, Forms, Index, IndexRead, Info, Layout, Macros, Netlist, Open, OpenWires, Pages, PagesRead, Parts, Printing, Rest, Routing, Template, Wiring};
    let layout_and_parts = |f: fn(&Project) -> Table| -> Option<(Vec<Area>, Arc<ReadsFn>)> { Some((vec![Layout, Parts], Arc::new(move |rd: &Reader| Ok(f(&rd.view(&[Layout, Parts])))))) };
    let project: [Area; 2] = [Pages, Rest];
    match k {
        ReportKind::RackElevation => layout_and_parts(rack_elevation),
        ReportKind::PvStrings => layout_and_parts(pv_strings),
        ReportKind::KnxDevices => Some((vec![Pages, Rest, Parts], Arc::new(|rd: &Reader| Ok(knx_devices(&rd.view(&[Pages, Rest, Parts])))))),
        ReportKind::Lighting => layout_and_parts(openecraft_core::lighting::report::table),
        ReportKind::TerminalDiagram => Some((vec![PagesRead, Rest, Netlist, Open, Connections], Arc::new(|rd: &Reader| Ok(terminals::terminal_diagram_kept(rd))))),
        // Its column "Location" counts the columns: a scope of its own, as for the connection list.
        ReportKind::TerminalPoints => Some((
            vec![Pages, Rest, Netlist, Open, Connections],
            Arc::new(move |rd: &Reader| {
                let prj = rd.view(&project);
                Ok(openecraft_core::frame::with_column_offsets(&prj, || terminals::terminal_points(&prj, rd.netlist(), rd.open(), rd.connections())))
            }),
        )),
        ReportKind::CopperBars => layout_and_parts(copper_bars),
        ReportKind::CableSizing => Some((vec![Pages, Rest, Connections], Arc::new(move |rd: &Reader| Ok(cable_sizing(&rd.view(&project), rd.connections()))))),
        ReportKind::ElectroFluid => Some((vec![Pages, Rest, Index], Arc::new(move |rd: &Reader| Ok(fluid_reports::electro_fluid(&rd.view(&project), rd.index()))))),
        ReportKind::PotentialList => Some((vec![Pages, Rest, Netlist], Arc::new(move |rd: &Reader| Ok(potential_list(&rd.view(&project), rd.netlist()))))),
        ReportKind::ConnectionList => Some((vec![PagesRead, Rest, Netlist, Open, Connections], Arc::new(|rd: &Reader| Ok(connections::connection_list_kept(rd))))),
        // The property columns read the project information when a format shows it (`project.name`).
        // The locations of the devices count the columns: a scope of its own, as for the connection list.
        ReportKind::DeviceList => Some((
            vec![PagesRead, Rest, Info, IndexRead],
            Arc::new(move |rd: &Reader| Ok(device_list::of_reader(rd))),
        )),
        ReportKind::StructureOverview => Some((vec![Pages, Rest], Arc::new(move |rd: &Reader| Ok(structure_overview::structure_overview(&rd.view(&project)))))),
        ReportKind::TableOfContents => Some((vec![Pages, Rest], Arc::new(move |rd: &Reader| Ok(toc(&rd.view(&project)))))),
        ReportKind::CableTotals => Some((vec![Rest], Arc::new(|rd: &Reader| Ok(totals::cable_totals(&rd.view(&[Rest])))))),
        ReportKind::FluidDeviceGroups => Some((vec![Pages, Rest, Index], Arc::new(move |rd: &Reader| Ok(fluid_reports::groups(&rd.view(&project), rd.index()))))),
        ReportKind::HoseConfiguration => Some((vec![Pages, Rest, Open, Routing], Arc::new(move |rd: &Reader| Ok(fluid_reports::configuration(&rd.view(&project), rd.open(), rd.routing()))))),
        ReportKind::PanelLegend => Some((vec![Rest, Index], Arc::new(|rd: &Reader| Ok(diagrams::panel_legend(&rd.view(&[Rest]), rd.index()))))),
        // The report forms name the part columns; the layout gives enclosures, rails and ducts, the wiring its ferrules,
        // the 3D routes the length of a sleeve on a harness without a stored topology.
        ReportKind::BillOfMaterials => Some((
            vec![PagesRead, Rest, Layout, Parts, Forms, IndexRead, Connections, Ends, Wiring, Routing],
            Arc::new(move |rd: &Reader| Ok(bom(&rd.view(&[PagesRead, Rest, Layout, Parts, Forms]), rd.index(), rd, rd.ends()))),
        )),
        ReportKind::DevicePartsList | ReportKind::PartCompanies => {
            let table = if k == ReportKind::DevicePartsList { inventory::parts_list } else { inventory::companies };
            Some((
                vec![PagesRead, Rest, Layout, Parts, IndexRead, Connections, Ends, Wiring, Routing],
                Arc::new(move |rd: &Reader| Ok(table(&rd.view(&[PagesRead, Rest, Layout, Parts]), rd.index(), rd, rd.ends()))),
            ))
        }
        ReportKind::PlugOverview => Some((vec![Pages, Rest, Netlist, Open], Arc::new(move |rd: &Reader| Ok(inventory::plug_overview(&rd.view(&project), rd.netlist(), rd.open()))))),
        ReportKind::SymbolOverview => Some((vec![Pages, Rest], Arc::new(move |rd: &Reader| Ok(inventory::symbol_overview(&rd.view(&project)))))),
        ReportKind::FormsOverview => Some((vec![Pages, Rest, Forms], Arc::new(|rd: &Reader| Ok(inventory::forms_overview(&rd.view(&[Pages, Rest, Forms])))))),
        ReportKind::FrameOverview => Some((vec![Pages, Rest, Forms], Arc::new(|rd: &Reader| Ok(inventory::frame_overview(&rd.view(&[Pages, Rest, Forms])))))),
        ReportKind::OptionsOverview => Some((vec![Pages, Rest], Arc::new(move |rd: &Reader| Ok(inventory::options_overview(&rd.view(&project)))))),
        // The places of the steps count the columns: a scope of its own, as for the connection list.
        ReportKind::ConnectionTracking => Some((
            vec![Pages, Rest, Netlist, Connections],
            Arc::new(move |rd: &Reader| {
                let prj = rd.view(&project);
                Ok(openecraft_core::frame::with_column_offsets(&prj, || connection_tracking(&prj, rd.netlist(), rd.connections())))
            }),
        )),
        ReportKind::AssemblyOverview => Some((
            vec![Pages, Rest, Layout, Parts, Index, Connections, Ends, Wiring, Routing],
            Arc::new(move |rd: &Reader| Ok(overviews::assembly_overview(&rd.view(&[Pages, Rest, Layout, Parts]), rd.index(), rd, rd.ends()))),
        )),
        ReportKind::TitlePage => Some((vec![Pages, Rest, Info, Template], Arc::new(|rd: &Reader| Ok(overviews::title_page(&rd.view(&[Pages, Rest, Info, Template])))))),
        ReportKind::PlacedMacros => Some((vec![Pages, Rest, Macros], Arc::new(|rd: &Reader| Ok(overviews::placed_macros(&rd.view(&[Pages, Rest, Macros])))))),
        // The references to the cards count the columns: a scope of its own, as for the connection list.
        ReportKind::PlcCardOverview => Some((
            vec![Pages, Rest, Parts, Index],
            Arc::new(|rd: &Reader| {
                let prj = rd.view(&[Pages, Rest, Parts]);
                Ok(openecraft_core::frame::with_column_offsets(&prj, || overviews::plc_card_overview(&prj, rd.index())))
            }),
        )),
        ReportKind::CableOverview => Some((vec![Pages, Rest, Connections], Arc::new(move |rd: &Reader| Ok(cable_overview(&rd.view(&project), rd.connections()))))),
        ReportKind::CableDiagram => Some((vec![Pages, Rest, Connections], Arc::new(move |rd: &Reader| Ok(cable_diagram(&rd.view(&project), rd.connections()))))),
        ReportKind::TemperatureRise => Some((vec![Pages, Rest], Arc::new(move |rd: &Reader| Ok(openecraft_core::climate::rise::table(&rd.view(&project)))))),
        ReportKind::ShortCircuit => Some((vec![Pages, Rest, Netlist, Connections], Arc::new(move |rd: &Reader| Ok(electrical_reports::short_circuit(&rd.view(&project), rd.netlist(), rd.connections()))))),
        ReportKind::Selectivity => Some((vec![Pages, Rest, Netlist, Connections], Arc::new(move |rd: &Reader| Ok(electrical_reports::selectivity(&rd.view(&project), rd.netlist(), rd.connections()))))),
        // Its column "Location" counts the columns: a scope of its own, as for the connection list.
        ReportKind::BoardOverview => Some((
            vec![Pages, Rest, Netlist, Connections],
            Arc::new(move |rd: &Reader| {
                let prj = rd.view(&project);
                Ok(openecraft_core::frame::with_column_offsets(&prj, || electrical_reports::board_overview(&prj, rd.netlist(), rd.connections())))
            }),
        )),
        ReportKind::PanelWiring => Some((vec![Pages, Rest, Wiring, OpenWires], Arc::new(move |rd: &Reader| Ok(panel_wiring(&rd.view(&project), rd.wiring(), rd.open_wires()))))),
        ReportKind::InstallationCircuits => Some((
            vec![Pages, Rest, Netlist, Connections, Routing],
            Arc::new(move |rd: &Reader| Ok(installation_circuits(&rd.view(&project), rd.netlist(), rd.connections(), rd.routing()))),
        )),
        // The locations of the pins count the columns: a scope of its own, as for the connection list.
        ReportKind::PlugDiagram => Some((
            vec![Pages, Rest, Netlist, Open],
            Arc::new(move |rd: &Reader| {
                let prj = rd.view(&project);
                Ok(openecraft_core::frame::with_column_offsets(&prj, || plug_diagram(&prj, rd.netlist(), rd.open())))
            }),
        )),
        // The enclosure of a marker is where its device is placed (`panel::locate`).
        ReportKind::Marking => Some((
            vec![Pages, Rest, Layout, Index, Connections],
            Arc::new(move |rd: &Reader| Ok(marking_report(&openecraft_core::marking::markers(&rd.view(&[Pages, Rest, Layout]), rd.index(), rd.connections())))),
        )),
        ReportKind::FluidNetlist => Some((vec![Pages, Rest, Open], Arc::new(move |rd: &Reader| Ok(fluid_reports::netlist(&rd.view(&project), rd.open()))))),
        ReportKind::Bonding => Some((vec![Rest], Arc::new(|rd: &Reader| Ok(bonding_list(&rd.view(&[Rest])))))),
        ReportKind::FieldRouting => Some((vec![Rest, Field], Arc::new(|rd: &Reader| Ok(field_routing(&rd.view(&[Rest]), rd.field()))))),
        ReportKind::DuctsRailsTotals => Some((vec![Rest], Arc::new(|rd: &Reader| Ok(totals::ducts_rails_totals(&rd.view(&[Rest])))))),
        ReportKind::DuctFill => Some((vec![Layout, DuctFill], Arc::new(|rd: &Reader| Ok(duct_fill_report(&rd.view(&[Layout]), rd.duct_fill()))))),
        ReportKind::Climate => Some((vec![Pages, Rest], Arc::new(move |rd: &Reader| Ok(climate_report(&rd.view(&project)))))),
        // The pages are where its rows lead to.
        ReportKind::DrillingPattern => Some((vec![Pages, Layout, Parts], Arc::new(|rd: &Reader| Ok(drilling_pattern(&rd.view(&[Pages, Layout, Parts])))))),
        ReportKind::CutoutLegend => Some((vec![Pages, Layout, Parts], Arc::new(|rd: &Reader| Ok(cutout_legend(&rd.view(&[Pages, Layout, Parts])))))),
        // The pages as they are and as the marked revision holds them.
        ReportKind::RevisionOverview => Some((vec![Pages, Rest, Printing], Arc::new(|rd: &Reader| Ok(revision_overview(&rd.view(&[Pages, Rest, Printing])))))),
        // The locations of the hoses count the columns: a scope of its own, as for the connection list.
        ReportKind::HoseList => Some((
            vec![Pages, Rest, Open, Routing],
            Arc::new(move |rd: &Reader| {
                let prj = rd.view(&project);
                Ok(openecraft_core::frame::with_column_offsets(&prj, || hose_list(&prj, rd.open(), rd.routing())))
            }),
        )),
        // The lengths come from the virtual wiring or a stored topology.
        ReportKind::HarnessData => Some((vec![Pages, Rest, Connections, Wiring, Ends], Arc::new(move |rd: &Reader| Ok(harness_data(&rd.view(&project), rd, rd.ends()))))),
        // Those that run from the formats of their definition.
        _ => None,
    }
}

/// The search terms of a built-in report besides its title: the standards it follows
/// (with their national editions) and other names of it.
pub fn keywords(k: ReportKind) -> &'static [&'static str] {
    use ReportKind as K;
    match k {
        K::Inspection | K::InspectionSummary | K::InspectionSources => &[
            "DIN VDE 0100-600",
            "IEC 60364-6",
            "HD 60364-6",
            "ÖVE E 8101",
            "BS 7671",
            "Initial verification",
            "Erstprüfung",
            "Prüfprotokoll",
            "Messprotokoll",
        ],
        K::ShortCircuit => &["IEC 60909-0", "DIN EN 60909-0", "VDE 0102", "IEC 60364-4-41", "DIN VDE 0100-410"],
        K::BoardOverview => &["Fuse overview", "Circuit list", "Breaker schedule", "Panel schedule", "Sicherungsübersicht", "Stromkreisverteiler", "Sicherungsplan"],
        K::Selectivity => &["Discrimination", "IEC 60364-4-43", "DIN VDE 0100-430"],
        K::CableSizing => &["Voltage drop", "IEC 60204-1", "IEC 60364-5-52", "DIN VDE 0100-520", "DIN VDE 0298-4"],
        K::LoadCalculation => &["Diversity factor", "IEC 61439-1", "DIN EN 61439-1"],
        K::TemperatureRise => &["IEC 61439-1", "DIN EN 61439-1", "IEC/TR 60890", "DIN IEC/TR 60890", "VDE 0660-507", "Heat dissipation", "Erwärmungsnachweis", "Verlustleistung"],
        K::SafetyFunctions => &["ISO 13849-1", "DIN EN ISO 13849-1", "Performance level", "SIL"],
        K::Verification => &["IEC 60204-1", "IEC 61439-1", "UL 508A", "NFPA 79", "ISO 13849-1"],
        K::BillOfMaterials => &["BOM", "Parts list"],
        K::DevicePartsList => &["Parts list", "Device-wise", "Artikelstückliste", "Nomenclature"],
        K::PartCompanies => &["Vendors", "Addresses", "Herstellerliste", "Lieferantenliste"],
        K::SymbolOverview => &["Legend", "Symbolübersicht"],
        K::FormsOverview => &["Title blocks", "Formulardokumentation"],
        K::FrameOverview => &["Sheet format", "Normblattdokumentation"],
        K::OptionsOverview => &["Variants", "Projektoptionen"],
        K::TerminalPoints => &["Connection points", "Connection point-specific", "Anschlussbezogen", "Clamps"],
        K::ConnectionTracking => &["Signal path", "Trace", "Wire path", "Verbindungsverfolgung"],
        K::KnxDevices => &["KNX", "ETS", "Physical address", "Bus load", "Line coupler", "Physikalische Adresse", "Busspannungsversorgung"],
        K::DrillingPattern => &["Drilling plan", "Hole pattern", "Bohrbild", "NC"],
        K::CutoutLegend => &["Cut-out legend", "Openings", "Drilling view", "Ausbruchlegende", "Durchbrüche"],
        K::AssemblyOverview => &["Modules", "Components", "Baugruppenübersicht"],
        K::PlacedMacros => &["Placeholder objects", "Value sets", "Macro boxes", "Platzhalterobjekte"],
        K::TitlePage => &["Cover sheet", "Project properties", "Project data", "Titelblatt", "Deckblatt"],
        K::PlcCardOverview => &["Modules", "Rack", "I/O cards", "SPS-Kartenübersicht"],
        K::StructureOverview => &["IEC 81346", "IEC 61355", "Legend", "Strukturkennzeichenübersicht"],
        K::CableTotals => &["Cable drums", "Kabeltrommel"],
        K::DuctsRailsTotals => &["Wiring duct", "Mounting rail", "Cut list", "Kabelkanal", "Tragschiene"],
        K::AssemblyRatings => &["IEC 61439-1", "IEC 61439-2", "DIN EN 61439", "Rating plate", "Typenschild", "InA", "Icw", "Icc", "Rated diversity factor"],
        K::CopperBars => &["Busbar", "Flat pattern", "Copper unfolding", "Kupferschiene", "Abwicklung"],
        K::Lighting => &["Illuminance", "Lux", "Uniformity", "Luminaires", "EN 12464-1", "DIN EN 12464-1", "Beleuchtungsstärke", "Lichtberechnung", "Leuchten"],
        _ => &[],
    }
}

/// The copper bars: profile, count, developed length, the number of bends, holes and
/// slots, and the problems of each; its graphical form draws each bar from its geometry
/// (the bar and the rules it is developed by, the last column).
fn copper_bars(prj: &Project) -> Table {
    use openecraft_core::manufacturing::num;
    let mut t = Table::with_widths(&[
        (tr_const!("Copper bar"), 1.0),
        (tr_const!("Enclosure"), 0.7),
        (tr_const!("Profile (mm)"), 0.7),
        (tr_const!("Count"), 0.4),
        (tr_const!("Developed length (mm)"), 0.8),
        (tr_const!("Bends"), 0.4),
        (tr_const!("Holes"), 0.4),
        (tr_const!("Slotted holes"), 0.5),
        (tr_const!("Problems"), 2.6),
        (tr_const!("Geometry"), 1.0),
    ]);
    let mf = &prj.layout.manufacturing;
    for b in &mf.bars {
        let f = b.flat(&mf.bar_rules);
        let slots = f.holes.iter().filter(|h| h.slot > h.diameter).count();
        let row = vec![
            b.name.clone(),
            b.enclosure.clone(),
            format!("{} x {}", num(b.width), num(b.thickness)),
            b.count.max(1).to_string(),
            num(f.length),
            f.bends.len().to_string(),
            (f.holes.len() - slots).to_string(),
            slots.to_string(),
            f.problems.join("; "),
            openecraft_core::manufacturing::bars::geometry_text(b, &mf.bar_rules),
        ];
        t.push(row, None);
    }
    t
}

/// Every hole and cutout of the faces of the enclosures: its kind (the letter of the
/// drilling pattern page), its dimensions from the bottom left corner of the face (as
/// the NC data), size, thread and how it is made, and the item it is for; each kind
/// closed by its count.
fn drilling_pattern(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Enclosure"), 0.7),
        (tr_const!("Face"), 0.9),
        (tr_const!("Kind"), 0.4),
        (tr_const!("X (mm)"), 0.6),
        (tr_const!("Y (mm)"), 0.6),
        (tr_const!("Size"), 0.8),
        (tr_const!("Thread"), 0.5),
        (tr_const!("Operation"), 1.3),
        (tr_const!("Item"), 0.9),
    ]);
    t.other_tag_columns = vec![8];
    for e in &prj.layout.enclosures {
        let page = drilling_page(prj, e);
        for f in openecraft_core::production::drilling(e, prj) {
            let face = panel::Sheet { face: f.face, leaf: f.leaf }.front_title(e);
            for (k, kind) in f.kinds.iter().enumerate() {
                for x in f.features.iter().filter(|x| x.kind == k) {
                    let item = machined_for(e, x.item);
                    let row = vec![e.name.clone(), face.clone(), kind.label.clone(), openecraft_core::production::dim(x.x), openecraft_core::production::dim(x.y), kind.size(), kind.thread(), kind.operation().to_string(), item];
                    t.push(row, page.map(|pg| (pg, x.item)));
                }
                let total = vec![e.name.clone(), face.clone(), kind.label.clone(), String::new(), String::new(), kind.size(), kind.thread(), tr_fmt!("{} in all", kind.count), String::new()];
                t.push(total, None);
            }
        }
    }
    t
}

/// The page the holes and cutouts of an enclosure are shown on: its drilling pattern, else its layout.
fn drilling_page(prj: &Project, e: &panel::Enclosure) -> Option<usize> {
    let of = |kind: PageKind| prj.pages.iter().position(|pg| pg.kind == kind);
    of(PageKind::Drilling(e.id)).or_else(|| of(PageKind::Mounting(e.id)))
}

/// What a hole or cutout is for: the tag of the item, else its kind, or the name of the mounting plane.
fn machined_for(e: &panel::Enclosure, id: u64) -> String {
    e.item(id).map(|i| if i.tag.is_empty() { i.kind.title().to_string() } else { i.tag.clone() }).or_else(|| panel::plane(e, id).map(|pl| pl.name.clone())).unwrap_or_default()
}

/// Every cutout of the faces of the enclosures: its letter on the drilling pattern page, its shape, its middle from the
/// bottom left corner of the face (as the NC data), its size before it is turned, corner radius and turn, and the item
/// it is for.
fn cutout_legend(prj: &Project) -> Table {
    use openecraft_core::production::dim;
    let mut t = Table::with_widths(&[
        (tr_const!("Enclosure"), 0.7),
        (tr_const!("Face"), 0.9),
        (tr_const!("Kind"), 0.4),
        (tr_const!("Shape"), 0.9),
        (tr_const!("X (mm)"), 0.6),
        (tr_const!("Y (mm)"), 0.6),
        (tr_const!("Width (mm)"), 0.6),
        (tr_const!("Height (mm)"), 0.6),
        (tr_const!("Corner radius (mm)"), 0.6),
        (tr_const!("Turn (°)"), 0.5),
        (tr_const!("Item"), 0.9),
    ]);
    t.other_tag_columns = vec![10];
    let some = |v: f32| if v.abs() < 0.05 { String::new() } else { dim(v) };
    for e in &prj.layout.enclosures {
        let page = drilling_page(prj, e);
        for f in openecraft_core::production::drilling(e, prj) {
            let face = panel::Sheet { face: f.face, leaf: f.leaf }.front_title(e);
            for x in &f.features {
                let kind = &f.kinds[x.kind];
                let Some(o) = &kind.opening else { continue };
                let (radius, turn) = if o.is_round() { (0.0, 0.0) } else { (o.radius, o.angle) };
                let row = vec![e.name.clone(), face.clone(), kind.label.clone(), o.shape_title().to_string(), dim(x.x), dim(x.y), dim(o.w), dim(o.h), some(radius), some(turn), machined_for(e, x.item)];
                t.push(row, page.map(|pg| (pg, x.item)));
            }
        }
    }
    t
}

fn hose_list(prj: &Project, open: &Netlist, routing: &openecraft_core::routing3d::Routing) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Hose no."), 0.7),
        (tr_const!("From"), 1.4),
        (tr_const!("To"), 1.4),
        (tr_const!("Medium"), 1.1),
        (tr_const!("Nominal size"), 0.8),
        (tr_const!("Colour"), 0.6),
        (tr_const!("Length (m)"), 0.7),
        (tr_const!("Page"), 0.6),
    ]);
    t.other_tag_columns = vec![1, 2];
    let mut total = 0.0;
    for h in routing.hoses(prj, open) {
        total += h.effective_length();
        t.push(hose_cells(prj, &h).into(), Some((h.a.page, prj.pages[h.a.page].symbols[h.a.sym].id)));
    }
    if total > 0.0 {
        let mut last = vec![String::new(); 8];
        last[5] = tr("Total").into();
        last[6] = format!("{total:.2}");
        t.push(last, None);
    }
    t
}

/// The cells of a hose in the hose list, the first properties of a hose in a report definition.
pub(crate) fn hose_cells(prj: &Project, h: &openecraft_core::fluid::Hose) -> [String; 8] {
    let length = openecraft_core::fluid::length_text(h.effective_length());
    let page = loc_str(prj, h.a.page, prj.pages[h.a.page].symbols[h.a.sym].pos);
    [h.number.clone(), h.from.clone(), h.to.clone(), h.medium.title().into(), h.size.clone(), h.color.clone(), length, page]
}

/// Field cables: ends, route through the network, lengths and status.
fn field_routing(prj: &Project, plan: &openecraft_core::field::Plan) -> Table {
    let f = &prj.field;
    let mut t = Table::with_widths(&[
        (tr_const!("Cable"), 0.8),
        (tr_const!("From"), 1.0),
        (tr_const!("To"), 1.0),
        (tr_const!("Class"), 0.6),
        (tr_const!("Route"), 2.6),
        (tr_const!("Network (m)"), 0.7),
        (tr_const!("Length (m)"), 0.7),
        (tr_const!("Cut length (m)"), 0.7),
        (tr_const!("Status"), 1.4),
    ]);
    t.other_tag_columns = vec![0, 1, 2];
    for c in &plan.cables {
        let route: Vec<String> = c.segments.iter().map(|&s| f.segment_name(s)).collect();
        let m = |v: f32| if c.routed() { format!("{v:.1}") } else { "–".into() };
        t.push(
            vec![c.cable.clone(), c.ends[0].clone(), c.ends[1].clone(), c.class.title().into(), route.join(" › "), m(c.network), m(c.length), m(c.cut), c.status_text()],
            None,
        );
    }
    t
}

/// The 19-inch racks from the top unit down: what each part takes, then the free units.
fn rack_elevation(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Rack"), 0.7),
        (tr_const!("Units"), 0.6),
        (tr_const!("Device"), 0.8),
        (tr_const!("Part"), 1.1),
        (tr_const!("Description"), 2.2),
        (tr_const!("Depth (mm)"), 0.6),
    ]);
    t.other_tag_columns = vec![2];
    for e in prj.layout.enclosures.iter().filter(|e| panel::is_rack(e)) {
        // The front of the rack, then what is mounted from its rear (if anything).
        for face in panel::RACK_FACES {
            let taken = panel::rack::occupied_on(e, face);
            let rear = face == panel::Face::Rear;
            if rear && taken.is_empty() {
                continue;
            }
            for &(first, n, id) in &taken {
                let Some(it) = e.item(id) else { continue };
                let units = if n > 1 { format!("{} – {}", first + n - 1, first) } else { first.to_string() };
                let units = if rear { tr_fmt!("{} (rear)", units) } else { units };
                let desc = openecraft_core::parts::shown_part(prj, &it.part).map(|p| p.description.clone()).unwrap_or_default();
                t.push(vec![e.name.clone(), units, it.tag.clone(), it.part.clone(), desc, format!("{:.0}", it.d)], None);
            }
            let used: u32 = taken.iter().map(|o| o.1).sum();
            let total = panel::rack_units(e);
            let free = if rear { tr("free on the rear") } else { tr("free") };
            t.push(vec![e.name.clone(), format!("{} / {} U", total.saturating_sub(used), total), String::new(), String::new(), free.to_string(), String::new()], None);
        }
    }
    t
}

/// The strings of the PV arrays with their modules, inverter and tracker, their voltages
/// (highest: open circuit at the lowest temperature; lowest and mean: at maximum power at
/// the highest and the mean temperature), currents and power, then the total power and
/// the design temperatures.
/// The final circuits of the installation (from the schematic): protective device, its
/// cables, the rooms of their devices, length (routed in 3D, else estimated), current
/// and voltage drop.
fn installation_circuits(prj: &Project, nl: &Netlist, conns: &[Connection], routing: &openecraft_core::routing3d::Routing) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Circuit"), 1.0),
        (tr_const!("Protective device"), 0.7),
        (tr_const!("Rated current (A)"), 0.6),
        (tr_const!("Cable"), 1.1),
        (tr_const!("Rooms"), 1.2),
        (tr_const!("Devices"), 0.4),
        (tr_const!("Length (m)"), 0.5),
        (tr_const!("Current (A)"), 0.5),
        (tr_const!("Voltage drop (%)"), 0.6),
        (tr_const!("From the supply (%)"), 0.6),
    ]);
    t.other_tag_columns = vec![1, 3];
    let mut total = 0.0;
    let list = openecraft_core::installation::circuits(prj, nl, conns, Some(&|k: &str| routing.routed_length(k)));
    let supply = openecraft_core::installation::Supply::of(prj, nl, conns);
    for c in &list {
        let r = openecraft_core::installation::run(prj, &supply, c);
        let mut rooms: Vec<&str> = c.devices.iter().filter_map(|d| d.placed).map(|(ri, _)| prj.layout.enclosures[ri].name.as_str()).collect();
        rooms.sort();
        rooms.dedup();
        let mut cables: Vec<String> = c.legs.iter().filter(|l| !l.cable.is_empty()).map(|l| format!("{} {}", l.cable, l.cable_type).trim().to_string()).collect();
        cables.dedup();
        total += r.length;
        let length = if r.routed { format!("{:.1}", r.length) } else { format!("~{:.1}", r.length) };
        t.push(
            vec![
                c.text.clone(),
                c.breaker.clone(),
                r.rated.map_or_else(String::new, |v| format!("{v:.0}")),
                cables.join(", "),
                rooms.join(", "),
                format!("{}/{}", c.placed(), c.devices.len()),
                length,
                r.current.map_or_else(String::new, |v| format!("{v:.1}")),
                r.drop.map_or_else(String::new, |d| format!("{:.2}", d.1)),
                r.total().map_or_else(String::new, |v| format!("{v:.2}")),
            ],
            None,
        );
    }
    if total > 0.0 {
        let mut last = vec![String::new(); 10];
        last[5] = tr("Total").into();
        last[6] = format!("{total:.1}");
        t.push(last, None);
    }
    t
}

/// The KNX devices by line and individual address: part, functions placed of those its parts
/// provide, bus current; per line the current drawn and given.
fn knx_devices(prj: &Project) -> Table {
    use openecraft_core::knx;
    let mut t = Table::with_widths(&[
        (tr_const!("Line"), 0.5),
        (tr_const!("Individual address"), 0.7),
        (tr_const!("Device tag"), 0.7),
        (tr_const!("Part"), 1.0),
        (tr_const!("Description"), 2.0),
        (tr_const!("Functions placed"), 0.6),
        (tr_const!("Bus current (mA)"), 0.6),
        (tr_const!("Power supply (mA)"), 0.6),
    ]);
    t.other_tag_columns = vec![2];
    let devices = knx::devices(prj);
    for (line, mut members) in knx::lines(&devices) {
        members.sort_by(|a, b| a.address.cmp(&b.address).then_with(|| natural_cmp(&a.tag, &b.tag)));
        let line_text = line.map(|l| l.to_string()).unwrap_or_default();
        for d in &members {
            let current = if d.is_supply() { String::new() } else if d.current_known { format!("{:.0}", d.bus_current) } else { format!("~{:.0}", d.bus_current) };
            let supply = if d.is_supply() { format!("{:.0}", d.supply) } else { String::new() };
            let functions = format!("{} / {}", d.functions.0, d.functions.1);
            t.push(vec![line_text.clone(), d.address_text.clone(), d.tag.clone(), d.parts.join(", "), d.description.clone(), functions, current, supply], None);
        }
        let draw: f32 = members.iter().filter(|d| !d.is_supply()).map(|d| d.bus_current).sum();
        let given: f32 = members.iter().map(|d| d.supply).sum();
        t.push(vec![line_text, String::new(), String::new(), String::new(), tr_fmt!("Total of {} devices", members.len()), String::new(), format!("{draw:.0}"), format!("{given:.0}")], None);
    }
    t
}

fn pv_strings(prj: &Project) -> Table {
    use openecraft_core::panel::solar::strings;
    let mut t = Table::with_widths(&[
        (tr_const!("Building"), 0.6),
        (tr_const!("PV array"), 0.6),
        (tr_const!("String"), 0.5),
        (tr_const!("Modules"), 0.6),
        (tr_const!("Module"), 1.3),
        (tr_const!("Inverter"), 0.8),
        (tr_const!("MPPT"), 0.4),
        (tr_const!("U max (V)"), 0.6),
        (tr_const!("U mean (V)"), 0.6),
        (tr_const!("U min (V)"), 0.6),
        (tr_const!("I mpp (A)"), 0.6),
        (tr_const!("I sc max (A)"), 0.6),
        (tr_const!("Power (kWp)"), 0.6),
    ]);
    t.other_tag_columns = vec![5];
    let mut total = 0.0;
    for row in strings::all_strings(prj) {
        let s = row.string;
        let nums = row.values.map_or_else(
            || vec![String::new(); 6],
            |v| {
                total += v.power;
                vec![format!("{:.0}", v.voc_max), format!("{:.0}", v.vmp_mean), format!("{:.0}", v.vmp_min), format!("{:.1}", v.imp), format!("{:.1}", v.isc_max), format!("{:.2}", v.power / 1000.0)]
            },
        );
        let mut cells = vec![openecraft_core::panel::solar::place_name(&prj.layout, row.support), row.array.name.clone(), s.name.clone(), format!("{} × {}", s.series, s.parallel), row.array.module.clone(), s.inverter.to_string(), s.mppt.to_string()];
        cells.extend(nums);
        t.push(cells, None);
    }
    let d = &prj.layout.pv_design;
    let mut sum = vec![String::new(); 13];
    sum[0] = tr("Total").to_string();
    sum[12] = format!("{:.2}", total / 1000.0);
    t.push(sum, None);
    let mut temps = vec![String::new(); 13];
    temps[0] = tr_fmt!("Cell temperatures: {} °C (U max), {} °C (U mean), {} °C (U min)", format!("{:.0}", d.t_min), format!("{:.0}", d.t_mean), format!("{:.0}", d.t_max));
    t.push(temps, None);
    t
}

/// Bonding conductors, then the bonding points with their connection to the main
/// earthing terminal.
fn bonding_list(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[(tr_const!("From"), 1.2), (tr_const!("To"), 1.2), (tr_const!("Kind"), 1.2), (tr_const!("Cross-section"), 0.7), (tr_const!("Length (m)"), 0.6), (tr_const!("Part"), 1.0)]);
    for b in &prj.field.bonds {
        t.push(vec![b.a.clone(), b.b.clone(), b.kind.title().into(), b.cross_section.clone(), format!("{:.1}", b.length), b.part.clone()], None);
    }
    for p in openecraft_core::field::bonding::points(prj) {
        let state = if p.bonded { tr("bonded") } else { tr("not bonded") };
        t.push(vec![p.name, String::new(), p.kind.title().into(), String::new(), String::new(), state.into()], None);
    }
    t
}

/// The cells of a PCT loop in the PCT loop list, the first properties of a PCT loop in a report definition.
pub(crate) fn pct_loop_cells(l: &openecraft_core::process::LoopInfo) -> [String; 7] {
    let first = l.functions.first().map(String::as_str).unwrap_or("");
    [
        l.name.clone(),
        l.description.clone(),
        l.functions.join(", "),
        openecraft_core::process::variable(first).into(),
        l.range.clone(),
        l.devices.join(", "),
        l.status.title().into(),
    ]
}

pub(crate) fn loc_str(prj: &Project, page: usize, pos: openecraft_core::geom::P) -> String {
    openecraft_core::frame::reference(prj, page, pos)
}

/// The pages with a column per level of the page tree, or per page aspect in use
/// when the project chooses no levels.
fn toc(prj: &Project) -> Table {
    use openecraft_core::page_tree::Level;
    let mut levels = openecraft_core::page_tree::levels(&prj.structures);
    // The type of a page has its column anyway.
    levels.retain(|l| *l != Level::Type);
    if levels.is_empty() {
        levels = openecraft_core::structure::PAGE_ASPECTS.iter().filter(|k| prj.structures.page_aspect(k.key).is_some() || prj.pages.iter().any(|p| !k.of(p).is_empty())).map(Level::Page).collect();
    }
    let mut cols = vec![(tr_const!("Page"), 1.0)];
    cols.extend(levels.iter().map(|l| (l.title_key(), 1.0)));
    cols.extend([(tr_const!("Description"), 4.0), (tr_const!("Type"), 2.0), (tr_const!("Devices"), 1.0)]);
    let mut t = Table::with_widths(&cols);
    for (i, pg) in prj.pages.iter().enumerate() {
        let mut row = vec![pg.name.clone()];
        row.extend(levels.iter().map(|l| l.of(prj, pg)));
        row.extend([pg.description.clone(), pg.kind.label(), pg.symbols.len().to_string()]);
        t.push(row, Some((i, 0)));
    }
    t
}

/// The columns of the device list and the panel legend taken from a device's part:
/// header, relative width and value. Shown when a listed part has a value.
type PartColumn = (&'static str, f32, fn(&openecraft_core::parts::Part) -> &str);
pub(crate) const PART_COLUMNS: [PartColumn; 3] = [
    (tr_const!("Manufacturer"), 1.2, |p| &p.manufacturer),
    (tr_const!("Type number"), 1.4, |p| &p.type_number),
    (tr_const!("Order number"), 1.4, |p| &p.order_number),
];

/// A line of the bill of materials: its quantity, where it is used and the components of an
/// assembly below it.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct BomGroup {
    pub qty: f32,
    /// More than `qty` is needed: a length is not known.
    pub open: bool,
    pub used: Vec<String>,
    pub components: Vec<(String, f32)>,
}

/// Adds components to those of a line, summed per part in the order of first use.
fn add_components(to: &mut Vec<(String, f32)>, components: impl IntoIterator<Item = (String, f32)>) {
    for (part, n) in components {
        match to.iter_mut().find(|c| c.0 == part) {
            Some(c) => c.1 += n,
            None => to.push((part, n)),
        }
    }
}

/// The lines of the bill of materials by part number: the devices' parts and the components of
/// their assemblies from the bill of parts (roadmap 2.22), then harnesses, cables, field, layout,
/// wiring and marking material, whose assemblies are expanded the same way.
pub(crate) fn bom_groups(prj: &Project, idx: &Index, an: &dyn openecraft_core::harness::Wired, ends: &openecraft_core::production::Ends) -> BTreeMap<String, BomGroup> {
    bom_groups_of(prj, openecraft_core::bill::bill_of_parts(prj, idx, openecraft_core::bill::Scope::Project), idx, an, ends)
}

/// [`bom_groups`] with the bill of parts read already. In [`BomGroup::used`] the devices of its rows come first.
pub(crate) fn bom_groups_of(prj: &Project, bill: Vec<openecraft_core::bill::BillRow>, idx: &Index, an: &dyn openecraft_core::harness::Wired, ends: &openecraft_core::production::Ends) -> BTreeMap<String, BomGroup> {
    let mut groups: BTreeMap<String, BomGroup> = BTreeMap::new();
    for r in bill {
        match r.within.first() {
            Some(top) => add_components(&mut groups.entry(top.clone()).or_default().components, [(r.part, r.quantity)]),
            None => {
                let g = groups.entry(r.part).or_default();
                g.qty += r.quantity;
                // The rows of a device follow each other.
                if g.used.last() != Some(&r.tag) {
                    g.used.push(r.tag);
                }
            }
        }
    }
    // The quantity of each line beyond the devices': its assembly is expanded below.
    let mut loose: BTreeMap<String, f32> = BTreeMap::new();
    for Loose { part, quantity, open, used } in loose_material(prj, idx, an, ends) {
        let g = groups.entry(part.clone()).or_default();
        g.qty += quantity;
        g.open |= open;
        g.used.extend(used);
        *loose.entry(part).or_default() += quantity;
    }
    for (part, qty) in loose {
        if let Some(g) = groups.get_mut(&part) {
            add_components(&mut g.components, openecraft_core::parts::assembly_components(prj, &part, qty));
        }
    }
    groups
}

/// Material of the bill of materials that is no part of a device.
struct Loose {
    part: String,
    quantity: f32,
    /// More than `quantity` is needed: a length is not known.
    open: bool,
    /// Where it is used.
    used: Vec<String>,
}

/// The material of the bill of materials that is no part of a device. Metered cable without a length has the quantity 0.
fn loose_material(prj: &Project, idx: &Index, an: &dyn openecraft_core::harness::Wired, ends: &openecraft_core::production::Ends) -> Vec<Loose> {
    let mut out: Vec<Loose> = Vec::new();
    // Harnesses per piece, by their material or both, as the project says.
    let mut taken = openecraft_core::production::Taken::default();
    for h in &prj.harnesses {
        let (part, material) = openecraft_core::harness::material::billed(prj, h);
        if part {
            out.push(Loose { part: h.part.clone(), quantity: 1.0, open: false, used: vec![h.tag.clone()] });
        }
        // Its wires are noted also where only the part counts: their ferrules come with it.
        let lines = openecraft_core::harness::material::lines(prj, an, ends, h, &mut taken);
        out.extend(lines.into_iter().filter(|_| material).map(|l| Loose { part: l.part, quantity: l.quantity, open: l.unknown, used: vec![h.tag.clone()] }));
    }
    let mut add = |part: &str, quantity: f32, used: &mut dyn Iterator<Item = String>| out.push(Loose { part: part.to_string(), quantity, open: false, used: used.collect() });
    // Metered cable without a length must not become one metre of material.
    for c in prj.cables.iter().filter(|c| !c.part.is_empty()) {
        let metered = openecraft_core::parts::find_part(prj, None, &c.part).is_some_and(|p| p.quantity_unit == "m");
        let qty = if c.length.is_finite() && c.length > 0.0 { c.length } else if metered { 0.0 } else { 1.0 };
        add(&c.part, qty, &mut std::iter::once(c.tag.clone()));
    }
    // Cable carriers, bonding conductors and cable accessories in the field.
    for (part, qty, used) in openecraft_core::field::material(prj) {
        add(&part, qty, &mut used.into_iter());
    }
    // Enclosures, rails, ducts and busbars of the panel layout.
    for (part, qty, used) in panel::layout_material(prj) {
        add(&part, qty, &mut used.into_iter());
    }
    // Ferrules and terminals of the other wires of the panel.
    for (part, n) in openecraft_core::production::terminal_material_beside(prj, ends, an.wiring(), taken) {
        add(&part, n as f32, &mut std::iter::once("wiring".to_string()));
    }
    // Marker material.
    for (part, n) in openecraft_core::marking::material_counts(prj, idx, an.connections()) {
        add(&part, n as f32, &mut std::iter::once("marking".to_string()));
    }
    out
}

/// The parts of metered cables without a length: how much of them is needed is not known.
pub(crate) fn unknown_lengths(prj: &Project) -> BTreeSet<&String> {
    prj.cables
        .iter()
        .filter(|c| !c.part.is_empty() && !(c.length.is_finite() && c.length > 0.0))
        .filter(|c| openecraft_core::parts::find_part(prj, None, &c.part).is_some_and(|p| p.quantity_unit == "m"))
        .map(|c| &c.part)
        .collect()
}

/// The part data the forms of the bill of materials name (its standard form and its schemes)
/// that are not columns of its own, in the order they are named.
fn bom_part_columns(prj: &Project, own: &[Text]) -> Vec<&'static openecraft_core::properties::PropDef> {
    use openecraft_core::forms;
    let id = ReportId::from(ReportKind::BillOfMaterials);
    let schemes = forms::schemes(prj).into_iter().filter(|s| s.kind == id).map(|s| &s.form);
    let named = prj.library_report_form(id).into_iter().chain(schemes).flat_map(forms::named_columns);
    let mut out: Vec<&'static openecraft_core::properties::PropDef> = Vec::new();
    for d in named.filter(|n| !own.iter().any(|h| openecraft_core::table::header_matches(h, n))).filter_map(forms::part_column) {
        if !out.iter().any(|o| o.key == d.key) {
            out.push(d);
        }
    }
    out
}

/// The bill of materials; besides its own columns the part data its forms name (identifier,
/// order number, supplier, weight …), shown only by the forms that choose them.
fn bom(prj: &Project, idx: &Index, an: &dyn openecraft_core::harness::Wired, ends: &openecraft_core::production::Ends) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Pos"), 0.5),
        (tr_const!("Qty"), 0.6),
        (tr_const!("Unit"), 0.5),
        (tr_const!("Part number"), 1.8),
        (tr_const!("Type number"), 1.4),
        (tr_const!("Manufacturer"), 1.0),
        (tr_const!("Description"), 3.2),
        (tr_const!("Devices"), 2.0),
        (tr_const!("Unit price"), 0.9),
        (tr_const!("Total"), 0.9),
    ]);
    t.other_tag_columns = vec![7];
    t.device_link_columns = vec![7];
    let extra = bom_part_columns(prj, &t.headers);
    for d in &extra {
        t.on_demand.push(t.headers.len());
        t.headers.push(Text::Borrowed(d.name.as_str()));
        t.widths.push(1.2);
    }
    let part_cells = |p: &Part| extra.iter().map(|d| openecraft_core::properties::part_field(p, &d.key)).collect::<Vec<_>>();
    let groups = bom_groups(prj, idx, an, ends);
    let unknown_lengths = unknown_lengths(prj);
    // Wiring and mounting material may come straight from the built-in catalog.
    let cuts = panel::cut_pieces(prj);
    // Totals per currency: prices in different currencies are never added up.
    let mut sums: BTreeMap<String, (f32, bool)> = BTreeMap::new();
    for (pos, part) in crate::bill::numbers::positions(prj, groups.keys()) {
        let BomGroup { qty, open, used: tags, components } = &groups[part];
        // A part without a position number has none for what is below it either.
        let below = |k: usize| if pos.is_empty() { String::new() } else { format!("{pos}.{k}") };
        let pd = openecraft_core::parts::shown_part(prj, part).map(std::borrow::Cow::into_owned).unwrap_or_else(|| Part {
            description: "(part not in project – synchronize parts)".into(),
            currency: Some(openecraft_core::parts::currency(prj)).filter(|c| !c.is_empty()).unwrap_or(Part::default().currency),
            ..Default::default()
        });
        let total = pd.total_price(*qty);
        let unknown_length = *open || unknown_lengths.contains(part);
        // No price in the currency chosen for the project: the sum is not known either.
        let unpriced = openecraft_core::parts::price_missing(prj, &pd);
        let unknown = unknown_length || unpriced;
        if total != 0.0 || unknown {
            let s = sums.entry(pd.currency.clone()).or_default();
            // The totals as the lines show them, so that the column adds up to the sum.
            s.0 += (total * 100.0).round() / 100.0;
            s.1 |= unknown;
        }
        let uncertain = |value: String, zero: bool| if !unknown_length { value } else if zero { "?".into() } else { format!("{value} + ?") };
        let unit_price = if unpriced { "?".into() } else if pd.price_unit > 1 { format!("{:.2}/{}", pd.price, pd.price_unit) } else { format!("{:.2}", pd.price) };
        let cells = part_cells(&pd);
        t.push(
            [vec![
                pos.clone(),
                uncertain(if qty.fract() == 0.0 { format!("{qty:.0}") } else { format!("{qty:.2}") }, *qty == 0.0),
                pd.quantity_unit.clone(),
                part.clone(),
                pd.type_number,
                pd.manufacturer,
                pd.description,
                tags.join(", "),
                format!("{unit_price} {}", pd.currency),
                if unpriced { "?".into() } else { uncertain(format!("{total:.2}"), *qty == 0.0) },
            ], cells].concat(),
            None,
        );
        // Components of an assembly below it, included in its price.
        let first_cut = components.len() + 1;
        for (k, (sub, n)) in components.iter().enumerate() {
            let sd = openecraft_core::parts::shown_part(prj, sub).map(std::borrow::Cow::into_owned).unwrap_or_default();
            let cells = part_cells(&sd);
            t.push(
                [vec![
                    below(k + 1),
                    uncertain(if n.fract() == 0.0 { format!("{n:.0}") } else { format!("{n:.2}") }, *qty == 0.0),
                    sd.quantity_unit.clone(),
                    sub.clone(),
                    sd.type_number,
                    sd.manufacturer,
                    sd.description,
                    tr_fmt!("in {}", part),
                    String::new(),
                    tr("incl.").to_string(),
                ], cells].concat(),
                None,
            );
        }
        // Rails, ducts and busbars: the pieces to cut from it, per enclosure (no part
        // number: the material is the row above).
        for (k, (_, enclosure, length, n)) in cuts.iter().filter(|c| &c.0 == part).enumerate() {
            t.push(
                [vec![
                    below(first_cut + k),
                    n.to_string(),
                    tr("pcs").to_string(),
                    String::new(),
                    String::new(),
                    String::new(),
                    tr_fmt!("Cut length {} mm", panel::mm_text(*length)),
                    enclosure.clone(),
                    String::new(),
                    tr("incl.").to_string(),
                ], vec![String::new(); extra.len()]].concat(),
                None,
            );
        }
    }
    if !groups.is_empty() {
        let text = |sum: f32, unknown: bool| if !unknown { format!("{sum:.2}") } else if sum == 0.0 { "?".into() } else { format!("{sum:.2} + ?") };
        let mixed = sums.len() > 1;
        if sums.is_empty() {
            sums.insert(String::new(), (0.0, false));
        }
        // One sum per currency, each naming its currency, when the lines are priced in several.
        for (currency, (sum, unknown)) in sums {
            let mut last = vec![String::new(); 10 + extra.len()];
            last[6] = tr("Sum").into();
            last[9] = if mixed { format!("{} {currency}", text(sum, unknown)) } else { text(sum, unknown) };
            t.push(last, None);
            t.sum_rows += 1;
        }
    }
    // The totals of a report form add up the prices per currency of the unit price.
    t.units = vec![(9, 8)];
    t
}

fn marking_report(markers: &[openecraft_core::marking::Marker]) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Material"), 1.2),
        (tr_const!("Category"), 1.0),
        (tr_const!("Text"), 1.6),
        (tr_const!("Count"), 0.5),
        (tr_const!("Enclosure"), 0.8),
        (tr_const!("Belongs to"), 1.6),
    ]);
    t.other_tag_columns = vec![5];
    for m in markers {
        t.push(marking_cells(m).into(), None);
    }
    t
}

/// The cells of a marker in the marking report, the first properties of a marker in a report definition.
pub(crate) fn marking_cells(m: &openecraft_core::marking::Marker) -> [String; 6] {
    [m.material.clone(), m.category.title().into(), m.text.clone(), m.count.to_string(), m.enclosure.clone(), m.group.clone()]
}

/// Middle of the fullest stretch of a duct, on its centre line (plate coordinates).
pub(crate) fn fill_spot(prj: &Project, f: &panel::DuctFill) -> openecraft_core::geom::P {
    let e = &prj.layout.enclosures[f.enclosure];
    let mid = (f.from + f.to) / 2.0;
    match e.item(f.duct) {
        Some(d) if d.horizontal() => openecraft_core::geom::p(mid, d.center().y),
        Some(d) => openecraft_core::geom::p(d.center().x, mid),
        None => openecraft_core::geom::p(0.0, 0.0),
    }
}

fn duct_fill_report(prj: &Project, fill: &[panel::DuctFill]) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Enclosure"), 0.8),
        (tr_const!("Cable duct"), 1.2),
        (tr_const!("Position (mm)"), 0.9),
        (tr_const!("Length (mm)"), 0.8),
        (tr_const!("Wires"), 0.6),
        (tr_const!("Fullest stretch (mm)"), 1.0),
        (tr_const!("Fill level (%)"), 0.8),
        (tr_const!("Limit (%)"), 0.6),
    ]);
    for f in fill {
        let e = &prj.layout.enclosures[f.enclosure];
        let Some(d) = e.item(f.duct) else { continue };
        let at = fill_spot(prj, f);
        t.push(
            vec![
                e.name.clone(),
                if d.face == panel::Face::Door { format!("{} ({})", d.part, d.face.title()) } else { d.part.clone() },
                format!("{:.0} / {:.0}", at.x, at.y),
                format!("{:.0}", d.length()),
                f.total_wires.to_string(),
                format!("{:.0} – {:.0}", f.from, f.to),
                format!("{:.0}", f.percent),
                format!("{:.0}", prj.layout.duct_fill_limit),
            ],
            None,
        );
    }
    t
}

fn panel_wiring(prj: &Project, wiring: &[RoutedWire], open: &[OpenWire]) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Enclosure"), 0.8),
        (tr_const!("Wire no."), 0.7),
        (tr_const!("From"), 1.4),
        (tr_const!("To"), 1.4),
        (tr_const!("Potential"), 0.9),
        (tr_const!("Colour"), 0.6),
        ("Cross-section", 0.9),
        (tr_const!("Length (mm)"), 0.9),
        (tr_const!("Routing"), 1.2),
    ]);
    t.other_tag_columns = vec![2, 3];
    let mut total = 0.0;
    for w in wiring {
        total += w.length;
        t.push(
            vec![
                w.enclosure_names(&prj.layout),
                w.number.clone(),
                w.from.clone(),
                w.to.clone(),
                w.potential.clone(),
                w.color.clone(),
                w.cross_section.clone(),
                format!("{:.0}", w.length),
                w.routing().into(),
            ],
            None,
        );
    }
    if !wiring.is_empty() {
        let mut last = vec![String::new(); 9];
        last[6] = tr("Total").into();
        last[7] = format!("{total:.0}");
        t.push(last, None);
    }
    for w in open {
        t.push(
            vec![String::new(), w.number.clone(), w.from.clone(), w.to.clone(), w.potential.clone(), String::new(), String::new(), "–".into(), w.reason.into()],
            None,
        );
    }
    t
}

/// PLC addresses by net ([`addresses_by_net`]).
type Addresses = std::collections::HashMap<usize, String>;

/// The addresses of the PLC points on each net of `nl` (potentials joined through terminals and
/// plugs), so what lies behind a terminal or pin there: several joined by a comma. The nets of
/// supply potentials name none, also where a channel lands there with its common.
pub(crate) fn addresses_by_net(prj: &Project, nl: &Netlist) -> Addresses {
    use openecraft_core::model::potentials::PotentialKind as K;
    let mut found: std::collections::HashMap<usize, Vec<String>> = std::collections::HashMap::new();
    for p in openecraft_core::plc::points(prj, nl).into_iter().filter(|p| !p.address.trim().is_empty()) {
        let s = &prj.pages[p.page].symbols[p.sym];
        let Some(def) = prj.symbol(&s.sym) else { continue };
        let pins = match p.channel_index {
            Some(i) => openecraft_core::plc::channels::definitions(prj, p.id).get(i).map(|c| c.signal_pin.map_or_else(|| c.pins.clone(), |pin| vec![pin])).unwrap_or_default(),
            None => vec![def.plc_channel.as_ref().and_then(|c| c.signal_terminal()).and_then(|t| def.pins.iter().position(|q| q.label == t)).unwrap_or(0)],
        };
        for net in pins.iter().filter_map(|pin| nl.pin_net.get(&(p.id, *pin))) {
            let kind = nl.nets[*net].named.then(|| openecraft_core::potentials::net_kind(prj, &nl.nets[*net].name));
            let list = found.entry(*net).or_default();
            if !matches!(kind, Some(K::L | K::N | K::Pe | K::DcPlus | K::DcMinus)) && !list.contains(&p.address) {
                list.push(p.address.clone());
            }
        }
    }
    found.into_iter().filter(|(_, list)| !list.is_empty()).map(|(net, list)| (net, list.join(", "))).collect()
}

/// The PLC address behind the terminal or pin symbol `id` ([`addresses_by_net`]).
fn address_at(addresses: &Addresses, nl: &Netlist, id: u64) -> String {
    nl.pin_net.get(&(id, 0)).and_then(|n| addresses.get(n)).cloned().unwrap_or_default()
}

fn plug_diagram(prj: &Project, nl: &Netlist, open: &Netlist) -> Table {
    let drawn = openecraft_core::netlist::as_drawn(prj, nl);
    let nl = &*drawn;
    let mut t = Table::with_widths(&[
        (tr_const!("Plug"), 0.8),
        (tr_const!("Pin"), 0.6),
        (tr_const!("Socket side"), 3.0),
        (tr_const!("Pin side"), 3.0),
        (tr_const!("Potential"), 1.0),
        (tr_const!("Location"), 0.8),
        (tr_const!("Function text"), 1.6),
        (tr_const!("PLC address"), 0.8),
    ]);
    t.other_tag_columns = vec![0, 2, 3];
    let addresses = addresses_by_net(prj, nl);
    for plug in openecraft_core::plugs::plug_tags(prj) {
        for r in openecraft_core::plugs::rows(prj, &plug, nl, open) {
            let target = r.pins.first().map(|p| (p.page, p.id));
            let address = target.map(|(_, id)| address_at(&addresses, nl, id)).unwrap_or_default();
            t.push(vec![plug.clone(), r.label, r.socket, r.pin, r.potential, r.location, r.function_text, address], target);
        }
    }
    t
}

/// The connections in the order they are followed from device to device ([`openecraft_core::tracking`]), a way after the
/// other: named by its first and its last connection point, with a number where ways share both.
fn connection_tracking(prj: &Project, nl: &Netlist, conns: &[Connection]) -> Table {
    let drawn = openecraft_core::netlist::as_drawn(prj, nl);
    let nl = &*drawn;
    let drawn_connections = openecraft_core::netlist::connections_as_drawn(prj, conns);
    let conns = &*drawn_connections;
    let mut t = Table::with_widths(&[
        (tr_const!("Connection path"), 1.8),
        (tr_const!("Step no."), 0.4),
        (tr_const!("From"), 1.4),
        (tr_const!("To"), 1.4),
        (tr_const!("Potential"), 0.8),
        (tr_const!("Wire no."), 0.7),
        (tr_const!("Cable"), 0.8),
        (tr_const!("Core"), 0.5),
        (tr_const!("Page"), 0.6),
    ]);
    t.other_tag_columns = vec![0, 2, 3, 6];
    let mut names: HashMap<String, usize> = HashMap::new();
    for track in openecraft_core::tracking::tracks(prj, nl, conns) {
        let (Some(first), Some(last)) = (track.first(), track.last()) else { continue };
        let mut name = format!("{} – {}", pin_designation(prj, first.from), pin_designation(prj, last.to));
        let n = names.entry(name.clone()).or_default();
        *n += 1;
        if *n > 1 {
            name = format!("{name} ({n})");
        }
        for (k, s) in track.iter().enumerate() {
            let c = &conns[s.connection];
            let target = (s.to.page, prj.pages[s.to.page].symbols[s.to.sym].id);
            let cells = [name.clone(), (k + 1).to_string(), pin_designation(prj, s.from), pin_designation(prj, s.to), c.potential.clone(), c.number.clone(), c.cable.clone(), c.core.clone(), pin_place(prj, s.to)];
            t.push(cells.into(), Some(target));
        }
    }
    t
}

/// The cells of a connection in the connection list.
pub(crate) fn connection_cells(prj: &Project, c: &Connection) -> [String; 10] {
    [
        c.number.clone(),
        c.potential.clone(),
        pin_designation(prj, c.a),
        pin_designation(prj, c.b),
        pin_place(prj, c.a),
        c.color.clone(),
        c.cross_section.clone(),
        c.cable.clone(),
        c.core.clone(),
        // A jumper between two terminals by its kind, instead of a wire.
        if c.joint.is_empty() { c.wire_type.clone() } else { openecraft_core::strips::joint_title(c.joint).to_string() },
    ]
}

/// Where a connection leads: the symbol at its source end.
pub(crate) fn connection_target(prj: &Project, c: &Connection) -> Option<(usize, u64)> {
    Some((c.a.page, prj.pages[c.a.page].symbols[c.a.sym].id))
}

/// Where a connection end is drawn: its page, column and row as a cross reference shows them.
pub(crate) fn pin_place(prj: &Project, pin: PinRef) -> String {
    loc_str(prj, pin.page, prj.pages[pin.page].symbols[pin.sym].pos)
}

/// Device of a connection end (`-X1:3` → `-X1`).
pub(crate) fn device_of(prj: &Project, pin: PinRef) -> String {
    prj.pages[pin.page].symbols[pin.sym].tag.clone()
}

/// Connections of a cable, oriented alike: the end at the device where the first
/// connection starts comes first.
pub(crate) fn cable_connections<'a>(prj: &Project, conns: impl IntoIterator<Item = &'a Connection>, cable: &str) -> Vec<Connection> {
    let mut v: Vec<Connection> = conns.into_iter().filter(|c| c.cable == cable).cloned().collect();
    if let Some(first) = v.first() {
        let (from, to) = (device_of(prj, first.a), device_of(prj, first.b));
        for c in &mut v {
            if device_of(prj, c.b) == from || device_of(prj, c.a) == to {
                std::mem::swap(&mut c.a, &mut c.b);
            }
        }
    }
    v
}

pub(crate) fn sorted_cables(prj: &Project) -> Vec<&Cable> {
    let mut v: Vec<&Cable> = prj.cables.iter().collect();
    v.sort_by(|a, b| natural_cmp(&a.tag, &b.tag));
    v
}

/// The header `metres` of a column of cable lengths in the unit of the project.
fn in_unit(unit: CableLengthUnit, metres: &'static str) -> &'static str {
    match unit {
        CableLengthUnit::Metre => metres,
        CableLengthUnit::Foot => openecraft_core::table::other_unit(metres).unwrap_or(metres),
    }
}

/// `t` of the cable connections with the lengths in the unit of the project: its definition gives metres, as do the
/// definitions copied from it.
fn cable_lengths(prj: &Project, k: ReportKind, mut t: Table) -> Table {
    let unit = prj.wire_settings.cable_length_unit;
    if k != ReportKind::CableConnections || unit == CableLengthUnit::Metre || t.failed {
        return t;
    }
    if let Some(c) = t.headers.iter().position(|h| *h == "Length (m)") {
        t.headers[c] = Text::Borrowed(in_unit(unit, "Length (m)"));
        for cell in t.rows.iter_mut().filter_map(|r| r.get_mut(c)) {
            if let Ok(metres) = cell.parse() {
                *cell = unit.text(metres);
            }
        }
    }
    t
}

fn cable_overview(prj: &Project, conns: &[Connection]) -> Table {
    let unit = prj.wire_settings.cable_length_unit;
    let mut t = Table::with_widths(&[
        (tr_const!("Cable"), 1.0),
        (tr_const!("Type"), 1.6),
        (tr_const!("Cores used"), 0.8),
        ("Cross-section", 0.9),
        (in_unit(unit, "Length (m)"), 0.8),
        (tr_const!("From"), 1.6),
        (tr_const!("To"), 1.6),
        (tr_const!("Part number"), 1.4),
        (tr_const!("Description"), 2.0),
    ]);
    t.other_tag_columns = vec![0, 5, 6];
    for cable in sorted_cables(prj) {
        let used = cable_connections(prj, conns, &cable.tag);
        let ends = |f: fn(&Connection) -> PinRef| {
            let mut v: Vec<String> = used.iter().map(|c| device_of(prj, f(c))).collect();
            v.sort_by(|a, b| natural_cmp(a, b));
            v.dedup();
            v.join(", ")
        };
        let cores: BTreeSet<&str> = used.iter().map(|c| c.core.as_str()).collect();
        let target = used.first().map(|c| (c.a.page, prj.pages[c.a.page].symbols[c.a.sym].id));
        // Bus cables: all cores, ends at the ports.
        let links = openecraft_core::plc_hw::cable_links(prj, &cable.tag);
        let port_ends = |f: fn(&openecraft_core::plc_hw::BusConnection) -> &openecraft_core::plc_hw::PortRef| {
            links.iter().map(|c| openecraft_core::plc_hw::port_label(prj, f(c))).collect::<Vec<_>>().join(", ")
        };
        let (from, to, cores_used) = if used.is_empty() && !links.is_empty() {
            (port_ends(|c| &c.a), port_ends(|c| &c.b), cable.core_list().len())
        } else {
            (ends(|c| c.a), ends(|c| c.b), cores.len())
        };
        t.push(
            vec![
                cable.tag.clone(),
                cable.cable_type.clone(),
                format!("{}/{}", cores_used, cable.core_list().len()),
                cable.cross_section.clone(),
                unit.text(cable.length),
                from,
                to,
                cable.part.clone(),
                cable.description.clone(),
            ],
            target,
        );
    }
    t
}

fn cable_diagram(prj: &Project, conns: &[Connection]) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Cable"), 1.0),
        (tr_const!("Core"), 0.6),
        (tr_const!("From"), 1.6),
        (tr_const!("To"), 1.6),
        (tr_const!("Potential"), 1.0),
        (tr_const!("Wire no."), 0.8),
        ("Cross-section", 0.9),
    ]);
    t.other_tag_columns = vec![0, 2, 3];
    for cable in sorted_cables(prj) {
        let used = cable_connections(prj, conns, &cable.tag);
        let mut cores = cable.core_list();
        // Cores in use that the cable does not list (shown by the project check).
        for c in &used {
            if !cores.contains(&c.core) {
                cores.push(c.core.clone());
            }
        }
        let links = openecraft_core::plc_hw::cable_links(prj, &cable.tag);
        if used.is_empty() && !links.is_empty() {
            for link in links {
                for core in &cores {
                    let ends = (openecraft_core::plc_hw::port_label(prj, &link.a), openecraft_core::plc_hw::port_label(prj, &link.b));
                    t.push(vec![cable.tag.clone(), core.clone(), ends.0, ends.1, prj.plc.bus_name(link.bus).to_string(), String::new(), cable.cross_section.clone()], None);
                }
            }
            continue;
        }
        for core in cores {
            let on_core: Vec<&Connection> = used.iter().filter(|c| c.core == core).collect();
            if on_core.is_empty() {
                t.push(vec![cable.tag.clone(), core.clone(), "reserve".into(), String::new(), String::new(), String::new(), cable.cross_section.clone()], None);
            }
            for c in on_core {
                let cs = if c.cross_section.is_empty() { cable.cross_section.clone() } else { c.cross_section.clone() };
                t.push(
                    vec![
                        cable.tag.clone(),
                        core.clone(),
                        pin_designation(prj, c.a),
                        pin_designation(prj, c.b),
                        c.potential.clone(),
                        c.number.clone(),
                        cs,
                    ],
                    Some((c.a.page, prj.pages[c.a.page].symbols[c.a.sym].id)),
                );
            }
        }
    }
    t
}

/// The cells of a PLC point in the PLC assignment, the first properties of a PLC channel in a report definition.
pub(crate) fn plc_cells(p: &openecraft_core::plc::Point) -> [String; 6] {
    [p.card.clone(), p.address.clone(), p.io_kind().into(), p.function_text.clone(), p.connected.clone(), p.location.clone()]
}

fn revision_overview(prj: &Project) -> Table {
    let since = openecraft_core::revision::marked_index(prj).map(|i| prj.revisions[i].name.as_str()).unwrap_or("-");
    let mut t = Table::with_widths(&[(tr_const!("Page"), 0.8), (tr_const!("Change"), 0.8), (tr_const!("Item"), 0.8), (if since.is_empty() { tr_const!("Description") } else { tr_const!("Description (since last revision)") }, 3.0)]);
    for (page, kind, what, label, target) in openecraft_core::revision::overview(prj) {
        t.push(vec![page, kind, what, label], target);
    }
    t
}

/// The end treatment of the wire end `at` of the harness wire to `other`: the terminal and the stripping length set in
/// the harness, each where it is not set as the panel wiring treats the end. Empty when neither is known.
fn harness_end(prj: &Project, h: &openecraft_core::harness::Harness, ends: &openecraft_core::production::Ends, at: &(String, String), other: &(String, String), cross_section: &str) -> String {
    use openecraft_core::harness::{end_of, joined};
    let set = end_of(h, &at.0, &at.1);
    let otherwise = ends.end(prj, &joined(at), &joined(other), cross_section);
    let what = set.map(|e| e.terminal.clone()).filter(|t| !t.is_empty()).or_else(|| otherwise.map(|e| e.describe()));
    let strip = set.map(|e| e.strip).filter(|s| *s > 0.0).or_else(|| otherwise.map(|e| e.strip)).map(|s| format!("{s:.0}"));
    match (strip, what) {
        (Some(strip), Some(what)) => tr_fmt!("strip {} mm, {}", strip, what),
        (Some(strip), None) => tr_fmt!("strip {} mm", strip),
        (None, what) => what.unwrap_or_default(),
    }
}

/// Harness data: per harness its wires with lengths and end treatment, and a
/// summary row (wires, connectors, total length, bundle diameter).
fn harness_data(prj: &Project, an: &dyn openecraft_core::harness::Wired, ends: &openecraft_core::production::Ends) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Harness"), 0.9),
        (tr_const!("Wire no."), 0.7),
        (tr_const!("From"), 1.4),
        (tr_const!("To"), 1.4),
        (tr_const!("Colour"), 0.6),
        ("Cross-section", 0.9),
        (tr_const!("Length (mm)"), 0.8),
        (tr_const!("End treatment"), 1.6),
    ]);
    t.other_tag_columns = vec![0, 2, 3];
    for h in &prj.harnesses {
        let ws = an.harness_wires(prj, h);
        for w in ws.iter() {
            let end = [(&w.from, &w.to), (&w.to, &w.from)].map(|(at, other)| harness_end(prj, h, ends, at, other, &w.cross_section)).join(" / ");
            let length = if w.length > 0.0 { format!("{:.0}{}", w.length, if w.routed { "" } else { " *" }) } else { "?".into() };
            let fmt = openecraft_core::harness::joined;
            t.push(vec![h.tag.clone(), w.number.clone(), fmt(&w.from), fmt(&w.to), w.color.clone(), w.cross_section.clone(), length, end], w.target);
        }
        let total: f32 = ws.iter().map(|w| w.length).sum();
        let summary = format!(
            "{} wires, {} connectors, Ø {:.1} mm",
            ws.len(),
            openecraft_core::harness::connectors(&ws).len(),
            openecraft_core::harness::bundle_diameter(&ws)
        );
        t.push(vec![h.tag.clone(), String::new(), summary, String::new(), String::new(), tr("Total").into(), format!("{total:.0}"), h.description.clone()], None);
    }
    t
}

fn potential_list(prj: &Project, nl: &Netlist) -> Table {
    let drawn = openecraft_core::netlist::as_drawn(prj, nl);
    let nl = &*drawn;
    let mut t = Table::with_widths(&[
        (tr_const!("Potential"), 1.0),
        (tr_const!("Type"), 1.2),
        (tr_const!("Voltage"), 0.9),
        (tr_const!("Colour"), 0.6),
        (tr_const!("Cross-section"), 0.9),
        (tr_const!("Connection points"), 4.0),
        (tr_const!("Pages"), 1.5),
    ]);
    t.other_tag_columns = vec![5];
    let mut nets: Vec<_> = nl.nets.iter().filter(|n| n.named).collect();
    nets.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    for net in nets {
        let (pins, pages) = potential_cells(prj, net);
        let name = potential_name(prj, net);
        let def = prj.potential(&name).cloned().unwrap_or_default();
        let kind = if prj.potential(&name).is_some() { def.kind.title().to_string() } else { String::new() };
        t.push(vec![name, kind, def.voltage, def.color, def.cross_section, pins, pages], net_place(prj, net));
    }
    t
}

/// The name of a net in the potential list: with a short circuit all the potentials it joins.
pub(crate) fn potential_name(prj: &Project, net: &Net) -> String {
    openecraft_core::potentials::short_name(prj, net).unwrap_or_else(|| net.name.clone())
}

/// Where a net is shown: at the potential or interruption point that names it, else at its first connection point or wire.
pub(crate) fn net_place(prj: &Project, net: &Net) -> Option<(usize, u64)> {
    let symbol = |p: &PinRef| &prj.pages[p.page].symbols[p.sym];
    let naming = net.pins.iter().find(|p| prj.symbol(&symbol(p).sym).is_some_and(|d| matches!(d.func, Func::Potential | Func::Interruption)));
    naming.or(net.pins.first()).map(|p| (p.page, symbol(p).id)).or(net.wires.first().copied())
}

/// The connection points (tagged pins) and the pages of a net, as the potential list shows them.
pub(crate) fn potential_cells(prj: &Project, net: &Net) -> (String, String) {
    let mut pins: Vec<String> = net
        .pins
        .iter()
        .filter(|p| {
            let s = &prj.pages[p.page].symbols[p.sym];
            prj.symbol(&s.sym).map(|d| s.func(&d).has_tag()).unwrap_or(false)
        })
        .map(|p| pin_designation(prj, *p))
        .collect();
    pins.sort_by(|a, b| natural_cmp(a, b));
    pins.dedup();
    let pages: BTreeSet<usize> = net.pins.iter().map(|p| p.page).chain(net.wires.iter().map(|w| w.0)).collect();
    let pages: Vec<String> = pages.iter().map(|&p| prj.pages[p].name.clone()).collect();
    (pins.join(", "), pages.join(", "))
}

fn cable_sizing(prj: &Project, conns: &[Connection]) -> Table {
    let unit = prj.wire_settings.cable_length_unit;
    let mut t = Table::with_widths(&[
        (tr_const!("Cable"), 0.9),
        (in_unit(unit, "Length (m)"), 0.7),
        (tr_const!("Cross-section"), 0.9),
        (tr_const!("Load"), 0.8),
        (tr_const!("Current (A)"), 0.7),
        (tr_const!("Voltage (V)"), 0.7),
        (tr_const!("Voltage drop (V)"), 0.8),
        (tr_const!("Voltage drop (%)"), 0.8),
        (tr_const!("From the supply (%)"), 0.8),
        (tr_const!("Current capacity (A)"), 0.9),
        (tr_const!("Result"), 0.7),
        (tr_const!("Missing data"), 1.6),
        (tr_const!("Basis"), 1.8),
    ]);
    t.other_tag_columns = vec![0, 3, 11];
    let (limit, _) = openecraft_core::sizing::drop_limits(prj);
    let num = |v: Option<f32>, digits: usize| v.map(|x| format!("{x:.digits$}")).unwrap_or_else(|| "–".into());
    for d in openecraft_core::sizing::cable_drops(prj, conns) {
        // A cable without a load of a known current has nothing to compare.
        let result = d.verdict(limit).map_or("–", |v| v.title()).to_string();
        let missing = d.missing().iter().map(|t| t.text()).collect::<Vec<_>>().join("; ");
        let from_supply = d.from_supply().map(|x| x.1);
        t.push(
            vec![
                d.cable,
                format!("{:.1}", unit.from_metres(d.length)),
                d.cross_section,
                d.idle.map_or(d.load, |i| i.title().to_string()),
                num(d.current, 1),
                num(d.voltage, 0),
                num(d.drop.map(|x| x.0), 2),
                num(d.drop.map(|x| x.1), 2),
                num(from_supply, 2),
                num(d.ampacity, 1),
                result,
                missing,
                d.basis,
            ],
            None,
        );
    }
    t
}

fn climate_report(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Enclosure"), 0.9),
        (tr_const!("Surface (m²)"), 0.8),
        (tr_const!("Power loss (W)"), 0.8),
        (tr_const!("Inside (°C)"), 0.7),
        (tr_const!("Highest (°C)"), 0.7),
        (tr_const!("Cooling"), 1.4),
        (tr_const!("Heating (W)"), 0.7),
        (tr_const!("Dew point (°C)"), 0.7),
        (tr_const!("Devices without power loss"), 2.0),
    ]);
    t.other_tag_columns = vec![8];
    for e in prj.layout.enclosures.iter().filter(|e| !e.is_room()) {
        let r = openecraft_core::climate::calculate(prj, e);
        t.push(
            vec![
                e.name.clone(),
                if r.open { "–".into() } else { format!("{:.2}", r.surface) },
                format!("{:.0}", r.loss),
                format!("{:.1}", r.inside),
                format!("{:.0}", e.climate.inside_max),
                r.cooling.text(),
                if r.heating > 0.0 { format!("{:.0}", r.heating) } else { "–".into() },
                r.dew_point.map(|d| format!("{d:.1}")).unwrap_or_else(|| "–".into()),
                r.without_data.join(", "),
            ],
            None,
        );
    }
    t
}

#[cfg(test)]
mod tests;
