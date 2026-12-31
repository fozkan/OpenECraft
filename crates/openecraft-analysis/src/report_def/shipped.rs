//! The report definitions shipped with the program (roadmap 3.20): built-in reports that run
//! from a definition instead of a function.

use openecraft_core::forms::{ReportColumn, ReportDef, ReportRoot};
use openecraft_core::inspection::{Field, SourceField};
use openecraft_core::model::ReportKind;
use openecraft_i18n::tr_const;

fn col(header: &'static str, format: &str, width: f32) -> ReportColumn {
    ReportColumn { header: header.into(), format: format.into(), width, ..ReportColumn::default() }
}

/// A column holding device tags.
fn tags(header: &'static str, format: &str, width: f32) -> ReportColumn {
    ReportColumn { tags: true, ..col(header, format, width) }
}

/// The columns `first` and those of a connection at a connection point.
fn connected(mut first: Vec<ReportColumn>) -> Vec<ReportColumn> {
    first.extend([
        tags(tr_const!("Target"), "target", 1.5),
        col(tr_const!("Wire no."), "number", 0.7),
        tags(tr_const!("Cable"), "cable", 0.7),
        col(tr_const!("Core"), "core", 0.5),
        col(tr_const!("Colour"), "color", 0.5),
        col(tr_const!("Cross-section"), "cross_section", 0.8),
        col(tr_const!("Page"), "page", 0.7),
    ]);
    first
}

/// The definition a built-in report runs from. One whose table formats do not give, or not as fast,
/// has only a code step, its function ([`crate::reports::steps`], [`ReportDef::is_step`]): the
/// diagrams, the results of calculations and the reports below. The
/// potential list keeps its function: a long `connection_points` value would exceed the
/// formula's value limit (`MAX_SIZE`). So does the connection list: its definition takes
/// more than twice as long, as do those of the copper bars, the panel legend and the hose
/// configuration, also with many rows. So does the panel wiring: its total row stands between the routed
/// wires and the open ones and says `Total` in a column of texts, where the total row of a
/// definition comes last and has only aggregates. The field cable routing and the equipotential
/// bonding keep theirs too: their definitions take more than twice as long (3000 rows, debug build:
/// 22-23 vs 4 ms and 25 vs 2 ms, `time_the_route_reports_against_their_functions`), the
/// evaluator's cost of a cell against lists that only copy texts. So do the reports with a total or summary row that says what it sums (hose
/// list, cable totals, harness data, installation circuits), with a heading row before its
/// members (fluid device groups) and with columns that the structure settings choose (table
/// of contents), and the distribution board overview: a tree. The PV strings and the rack elevation read the layout and
/// the parts alone; every definition by formats reads the pages and the project information too, which would compute them again
/// with each edit of a page.
pub fn shipped(k: ReportKind) -> ReportDef {
    let (root, filter, columns) = match k {
        ReportKind::PlcAssignment => (
            ReportRoot::PlcChannel,
            "",
            vec![
                tags(tr_const!("PLC card"), "card", 1.0),
                col(tr_const!("Address"), "address", 1.0),
                col(tr_const!("Type"), "type", 0.8),
                col(tr_const!("Function text"), "function_text", 2.5),
                tags(tr_const!("Connected to"), "connected", 3.0),
                col(tr_const!("Location"), "location", 0.8),
                // Last: the graphical form reads the columns before it by their place.
                ReportColumn { optional: true, ..col(tr_const!("Symbolic address"), "symbolic", 1.5) },
            ],
        ),
        ReportKind::TubingList => (
            ReportRoot::Tubing,
            "",
            vec![
                col(tr_const!("Type"), "type", 0.6),
                col(tr_const!("Nominal size"), "size", 0.7),
                col(tr_const!("Medium"), "medium", 1.0),
                col(tr_const!("Part"), "part", 1.1),
                col(tr_const!("Pieces"), "pieces", 0.5),
                col(tr_const!("Total length (m)"), "length_text", 0.8),
                col(tr_const!("Bends"), "bends", 0.5),
                col(tr_const!("Fittings"), "fittings", 2.2),
            ],
        ),
        ReportKind::PctLoops => (
            ReportRoot::PctLoop,
            "",
            vec![
                col(tr_const!("PCT loop"), "name", 0.6),
                col(tr_const!("Description"), "description", 1.6),
                col(tr_const!("Functions"), "functions", 0.9),
                col(tr_const!("Measured variable"), "variable", 0.9),
                col(tr_const!("Range"), "range", 0.9),
                tags(tr_const!("Devices"), "devices", 1.3),
                col(tr_const!("Status"), "status", 0.9),
            ],
        ),
        ReportKind::TerminalConnections => (
            ReportRoot::Terminal,
            "",
            connected(vec![tags(tr_const!("Strip"), "strip", 0.7), col(tr_const!("Terminal"), "terminal", 0.6), col(tr_const!("Side"), "side", 0.7)]),
        ),
        ReportKind::PinConnections => (
            ReportRoot::PlugPin,
            "",
            connected(vec![tags(tr_const!("Plug"), "plug", 0.7), col(tr_const!("Pin"), "pin", 0.5), col(tr_const!("Side"), "side", 0.8)]),
        ),
        ReportKind::DeviceConnections => (
            ReportRoot::ConnectionPoint,
            "",
            connected(vec![tags(tr_const!("Device"), "device", 0.8), col(tr_const!("Connection point"), "point", 0.8), col(tr_const!("Function"), "function", 1.2)]),
        ),
        ReportKind::CableConnections => (
            ReportRoot::CableCore,
            "",
            vec![
                tags(tr_const!("Cable"), "cable", 0.8),
                col(tr_const!("Type"), "type", 1.1),
                col(tr_const!("Length (m)"), "length_text", 0.6),
                tags(tr_const!("Source"), "source", 1.4),
                col(tr_const!("Core"), "core", 0.6),
                tags(tr_const!("Target"), "target", 1.4),
                col(tr_const!("Wire no."), "number", 0.7),
                col(tr_const!("Potential"), "potential", 0.9),
                col(tr_const!("Cross-section"), "cross_section", 0.8),
            ],
        ),
        ReportKind::TerminalStripOverview => (
            ReportRoot::TerminalStrip,
            "",
            vec![
                tags(tr_const!("Strip"), "strip", 0.7),
                col(tr_const!("Description"), "description", 1.5),
                col(tr_const!("Enclosure"), "enclosure", 0.7),
                col(tr_const!("Terminals"), "terminals", 0.6),
                col(tr_const!("Spare"), "spares", 0.5),
                col(tr_const!("Connected"), "connected", 0.6),
                col(tr_const!("Jumpers"), "jumpers", 0.5),
                col(tr_const!("Length (mm)"), "length_text", 0.7),
                col(tr_const!("Parts"), "parts", 1.6),
                col(tr_const!("Pages"), "pages", 1.0),
            ],
        ),
        ReportKind::TerminalLineup => (
            ReportRoot::StripElement,
            "",
            vec![
                tags(tr_const!("Strip"), "strip", 0.7),
                col(tr_const!("Pos"), "number", 0.4),
                col(tr_const!("Element"), "element", 1.0),
                col(tr_const!("Designation"), "designation", 0.8),
                col(tr_const!("Jumper"), "jumper", 0.5),
                col(tr_const!("Part number"), "part", 1.6),
                col(tr_const!("Width (mm)"), "width_text", 0.7),
                col(tr_const!("Position (mm)"), "place", 1.0),
            ],
        ),
        ReportKind::RoutingList => (
            ReportRoot::Route,
            "",
            vec![
                col(tr_const!("Kind"), "kind", 0.5),
                tags(tr_const!("Designation"), "designation", 1.2),
                tags(tr_const!("From"), "from", 1.0),
                tags(tr_const!("To"), "to", 1.0),
                col(tr_const!("Class"), "class", 0.6),
                col(tr_const!("Enclosures"), "enclosures", 0.9),
                col(tr_const!("Length (mm)"), "length_text", 0.7),
                col(tr_const!("Cut length (mm)"), "cut_length_text", 0.7),
                col(tr_const!("Free air (mm)"), "free_air_text", 0.6),
                col(tr_const!("Bundles"), "bundles", 0.5),
                col(tr_const!("Status"), "status", 1.2),
            ],
        ),
        ReportKind::BundleList => (
            ReportRoot::Bundle,
            "",
            vec![
                col(tr_const!("Bundle"), "name", 0.5),
                col(tr_const!("Items"), "items", 0.5),
                col(tr_const!("Diameter (mm)"), "diameter_text", 0.7),
                col(tr_const!("Length (mm)"), "length_text", 0.7),
                col(tr_const!("Classes"), "classes", 1.0),
                col(tr_const!("Branches"), "branches", 0.6),
                col(tr_const!("Cable ties"), "cable_ties", 0.6),
                tags(tr_const!("Contents"), "contents", 3.0),
            ],
        ),
        ReportKind::SafetyFunctions => (
            ReportRoot::Safety,
            "",
            vec![
                col(tr_const!("Safety function"), "function", 1.0),
                col(tr_const!("Subsystem"), "subsystem", 0.9),
                col(tr_const!("Category"), "category", 0.5),
                col(tr_const!("DCavg (%)"), "dc_text", 0.5),
                col(tr_const!("MTTFd (years)"), "mttfd_text", 0.6),
                col(tr_const!("PFHd (1/h)"), "pfh_text", 0.6),
                col(tr_const!("PL"), "pl", 0.6),
                col(tr_const!("Required"), "required", 0.6),
                col(tr_const!("Result"), "result", 0.7),
                tags(tr_const!("Missing data"), "missing", 1.8),
            ],
        ),
        ReportKind::Verification => (
            ReportRoot::RuleCheck,
            "",
            vec![
                col(tr_const!("Rule set"), "set", 0.8),
                col(tr_const!("Rule"), "rule", 2.0),
                col(tr_const!("Checked"), "checked", 0.5),
                col(tr_const!("Violations"), "violations", 0.5),
                tags(tr_const!("Items"), "items", 1.6),
            ],
        ),
        ReportKind::Inspection => (
            ReportRoot::InspectionCircuit,
            "",
            vec![
                tags(tr_const!("Circuit"), "circuit", 0.7),
                col(tr_const!("Description"), "description", 1.4),
                col(tr_const!("Phases"), "phases", 0.6),
                tags(tr_const!("Cable"), "cables", 1.2),
                col(tr_const!("Cross-section"), "cross_section", 0.7),
                col(tr_const!("Protective device"), "protection", 0.8),
                tags(tr_const!("RCD"), "rcd", 1.0),
                col(tr_const!("Zs max (Ω)"), "zs_max_text", 0.6),
            ]
            .into_iter()
            .chain(Field::ALL.iter().filter(|f| f.is_test()).map(|f| col(f.title_key(), f.key(), 0.6)))
            .chain([col(tr_const!("Result"), "result", 0.7)])
            .chain(Field::ALL.iter().filter(|f| !f.is_test()).map(|f| col(f.title_key(), f.key(), if *f == Field::Remark { 1.4 } else { 0.8 })))
            .collect(),
        ),
        ReportKind::InspectionSummary => (
            ReportRoot::InspectionItem,
            "",
            vec![tags(tr_const!("Item"), "item", 2.4), col(tr_const!("Value"), "value", 1.6), col(tr_const!("Note"), "note", 1.4)],
        ),
        ReportKind::InspectionSources => (
            ReportRoot::InspectionSource,
            "",
            vec![
                tags(tr_const!("Source"), "source", 0.7),
                col(tr_const!("Description"), "description", 1.4),
                col(tr_const!("Output voltage (V)"), "voltage_text", 0.7),
                col(SourceField::Measure.title_key(), "measure", 1.0),
                col(SourceField::InsulationVoltage.title_key(), "insulation_voltage", 0.7),
                col(SourceField::Insulation.title_key(), "insulation", 0.7),
                col(tr_const!("Result"), "result", 0.7),
                col(SourceField::Remark.title_key(), "remark", 1.4),
            ],
        ),
        ReportKind::LoadCalculation => (
            ReportRoot::Load,
            "",
            vec![
                tags(tr_const!("Device"), "device", 0.8),
                col(tr_const!("Kind"), "type", 1.0),
                tags(tr_const!("Protective device"), "feeder", 0.8),
                col(tr_const!("Phases"), "phases", 0.7),
                col(tr_const!("Power (kW)"), "power_text", 0.6),
                col(tr_const!("Apparent power (kVA)"), "apparent_text", 0.8),
                col(tr_const!("Current (A)"), "current_text", 0.6),
            ],
        ),
        ReportKind::PowerSupplyBudget => (
            ReportRoot::PowerSupplyLoad,
            "",
            vec![
                tags(tr_const!("Power supply"), "supply", 0.8),
                tags(tr_const!("Device"), "device", 0.8),
                col(tr_const!("Current (A)"), "current_text", 0.6),
                col(tr_const!("Rated current (A)"), "rated_text", 0.7),
                col(tr_const!("Utilisation (%)"), "utilisation_text", 0.7),
            ],
        ),
        ReportKind::AssemblyRatings => (
            ReportRoot::Assembly,
            "",
            vec![
                col(tr_const!("Assembly"), "name", 1.0),
                col(tr_const!("Rated voltage (V)"), "voltage_text", 0.6),
                col(tr_const!("Frequency (Hz)"), "frequency_text", 0.5),
                col(tr_const!("InA (A)"), "rated_current_text", 0.5),
                col(tr_const!("RDF"), "diversity_text", 0.4),
                col(tr_const!("Icw (kA)"), "icw_text", 0.6),
                col(tr_const!("Ipk (kA)"), "ipk_text", 0.5),
                col(tr_const!("Icc (kA)"), "icc_text", 0.6),
                col(tr_const!("Degree of protection"), "protection", 0.6),
                col(tr_const!("Form of separation"), "separation", 0.6),
                tags(tr_const!("Incoming"), "incoming", 1.0),
                col(tr_const!("Outgoing circuits (A)"), "outgoing", 0.8),
                col(tr_const!("Ik max (kA)"), "ik_text", 0.5),
                col(tr_const!("ip (kA)"), "ip_text", 0.5),
            ],
        ),
        _ => return ReportDef { name: k.name().into(), code: k.name().into(), ..ReportDef::default() },
    };
    ReportDef { name: k.name().into(), root, filter: filter.into(), columns, ..ReportDef::default() }
}
