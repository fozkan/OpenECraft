//! The built-in project checks ("Prüfläufe"): finds typical engineering mistakes.
//! Every check is a registry entry ([`Check`]) with a snake_case name and a title, so
//! the front ends list and run them like the checks of plugins; [`builtin`] gives the
//! list, [`run_builtin`] the issues of all of them.

use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_core::ext::cancel::cancelled;
use openecraft_core::ext::Check;
use openecraft_core::index::Index;
use openecraft_core::model::*;
use openecraft_core::model::frame::PlotFrame;
use openecraft_core::netlist::{pin_designation, Netlist, PinRef};
use openecraft_core::panel::{self, RoutedWire};
use crate::reports::{fill_spot, loc_str};
use openecraft_core::analysis::Analysis;
use openecraft_core::report_queries::{Area, Reader};
use openecraft_core::issue::{json, Fix, Issue, IssueText, Severity, Value};
// By its name: `the_safety_checks_are_all_on_the_list_of_the_sign_offs` takes each entry that names `shortcircuit` for a
// safety check, and `cable_sizing`, which only reads the bars there, is not on that list.
use openecraft_core::shortcircuit::rated_bars;
use openecraft_core::harness::Wired;
use openecraft_core::symbols::Func;
use std::collections::{BTreeMap, BTreeSet, HashMap};

mod form_contents;
mod kinds;
mod parts;
pub mod unfixed;

/// A check that reads the `areas` of its reader and nothing else: `run` gets the project with only the project
/// areas among them ([`Reader::view`]) and the reader for the rest.
fn reading(name: &'static str, title: &'static str, areas: &'static [Area], run: impl Fn(&Project, &Reader) -> Vec<Issue> + Send + Sync + 'static) -> Check {
    Check::reading(name, title, areas, move |rd| Ok(run(&rd.view(areas), rd)))
}

/// The quick fix `text` (a catalog entry) with the texts `with`: the command of the plugins with its arguments. A check
/// gives one only where the message has a single repair; a test runs each of them (`quick_fixes` in `openecraft-api`).
fn quick_fix(text: &'static str, with: &[&String], command: &str, args: Value) -> Fix {
    Fix { text: IssueText::Template { key: text, args: with.iter().map(|t| t.to_string()).collect() }, command: command.into(), args }
}

/// The numbers that are not finite and that calculations take.
fn check_numbers(prj: &Project) -> Vec<Issue> {
    openecraft_core::numbers::problems(prj)
}

/// The trade of a built-in check ([`Check::trade`]): empty for those of the project as a whole (pages, names, parts,
/// languages, settings), else the trade of what it checks.
pub fn trade_of(check: &str) -> &'static str {
    match check {
        "numbers_not_finite" | "assembly_cycle" | "variant_cycle" | "part_number_case" | "part_number_twice" | "part_properties" | "part_system_numbers" | "part_symbols" | "accessories" | "required_accessories" | "main_functions" | "integration" | "foreign_keys" | "record_references" | "configurations" | "structure" | "irregular_tags" | "tag_adoption"
        | "representation_types" | "page_numbers" | "letter_codes" | "translations" | "readability" | "moved_lines" | "expensive_formats" | "standards"
        | "property_arrangements" | "preplanning" | "plot_frame_areas" | "values_at_disallowed_levels" | "item_numbers" | "bill_numbers" | "monitored_parts" | "open_tags" | "symbol_inputs" | "macro_values" | "form_contents" => "",
        "mounting_pages" | "duct_fill" | "climate" | "temperature_rise" | "enclosure_models" | "separation" | "mounting_marks" | "routing_3d" | "route_rules" | "door_crossings" | "drilling_data" => "mechanical",
        "fluid_and_process" => "fluid",
        "buildings" | "installation" | "knx" => "installation",
        _ => "electrical",
    }
}

/// The built-in checks in the order their issues are listed.
pub fn builtin() -> Vec<Check> {
    let checks = vec![
        reading("numbers_not_finite", tr_const!("Numbers that are not finite"), &[Area::Pages, Area::Rest, Area::Layout, Area::Forms, Area::Template], |prj, _| check_numbers(prj)).explained(tr_const!("The project holds a number that is infinite or no number, from a file with one too large for its field or from another program. What is calculated from it cannot be right, and other checks may pass over it in silence; the project cannot be saved with it either. Fix: correct the value at the place named, or save a copy without it (Rescue copy).")),
        reading("devices", tr_const!("Devices and connection points"), &[Area::Pages, Area::Rest, Area::Forms, Area::Template, Area::Index, Area::Netlist], |prj, rd| check(prj, rd.index(), rd.netlist())).explained(tr_const!("The drawing and the data of the devices do not fit: a contact without its coil, a main function placed twice, a connection point designation used twice, a symbol without a device tag, a part missing in the project, an interruption point without a counterpart or an open connection point. A short circuit between potentials is reported here too. Fix: correct the tag, the symbol or the part of the device named, or connect the open point; for a short circuit separate the wires that join the potentials.")),
        reading("jumpered_open_points", tr_const!("Open connection points of terminals on a jumper"), &[Area::Pages, Area::Rest, Area::Netlist], |prj, rd| open_points(prj, rd.netlist(), true)).explained(tr_const!("A terminal on a jumper has a connection point without a wire. The jumper connects the terminal, so the open point is often intended. Fix: connect the point if a wire is missing; otherwise nothing has to be done.")),
        reading("accessories", tr_const!("Part accessories"), &[Area::Pages, Area::Rest, Area::Template, Area::Index], |prj, rd| check_accessories(prj, rd.index())).explained(tr_const!("A device has an accessory that its parts do not list as fitting. It may belong to another part or a former one. Fix: choose an accessory that fits the part, or add it to the accessories of the part.")),
        reading("required_accessories", tr_const!("Required accessories"), &[Area::Pages, Area::Rest, Area::Index], |prj, rd| check_required_accessories(prj, rd.index())).explained(tr_const!("The part of a device names an accessory it cannot do without, and the device does not have it, so it is missing in the bill of materials. Fix: add the accessory to the device, or correct the accessories of the part.")),
        reading("main_functions", tr_const!("Main functions"), &[Area::Pages, Area::Rest, Area::Index], |prj, rd| check_main_functions(prj, rd.index())).explained(tr_const!("The device is in the device list or the panel layout with a part that has a main function (a coil, a circuit breaker, a lamp), or it is drawn on an overview page, but its main function is drawn nowhere. An item of the panel layout and an overview only show a main function. Fix: place the main function on a schematic page or in the single-line diagram, or delete the device if it is not needed.")),
        Check::declared("assembly_cycle", tr_const!("Assemblies that contain themselves"), |prj| prj.parts.iter().map(|p| (p.number.clone(), assembly_components(prj, p))).collect::<Vec<_>>(), |parts| check_assembly_cycles(parts)).explained(tr_const!("A part is an assembly that contains itself, directly or through one of its components, so its components cannot be counted. Fix: remove the part from the components that lead back to it.")),
        Check::declared("variant_cycle", tr_const!("Part variants that are their own base"), |prj| prj.parts.iter().map(|p| (p.number.clone(), if p.inherits() { p.variant_of.clone() } else { String::new() })).collect::<Vec<_>>(), |parts| check_variant_cycles(parts)).explained(tr_const!("A part is a variant of a part that is, in the end, a variant of it, so there is no base whose data the variants take. Fix: clear the base of one of the parts named.")),
        Check::declared("part_number_case", tr_const!("Part numbers that differ only in case"), part_numbers_alike, |groups| check_part_number_case(groups)).explained(tr_const!("Two part numbers differ only in upper and lower case. Most parts databases and ERP systems take them for one part, the project for two. Fix: write the part number the same way everywhere.")),
        Check::declared("part_number_twice", tr_const!("Part numbers given twice"), parts::given_twice, |found| parts::check_twice(found)).explained(tr_const!("Two parts of the project have the same part number, so a device that names it finds only the first. Fix: delete one of the parts or give it a number of its own.")),
        reading("part_properties", tr_const!("Faulty part properties"), &[Area::Rest], |prj, _| parts::check_properties(prj)).explained(tr_const!("A property of the part is missing or cannot be right, such as a negative size, a voltage without its unit or a datasheet that is no address. Reports and calculations take it as it is. Fix: correct the property in the parts management.")),
        Check::declared("part_system_numbers", tr_const!("ERP and PDM numbers of several parts"), parts::system_numbers, |found| parts::check_system_numbers(found)).explained(tr_const!("Several parts have the same number in the ERP or the PDM system, so an exchange with that system takes them for one part. Fix: correct the number of the part that does not belong to it.")),
        Check::declared("part_symbols", tr_const!("Symbols of part functions"), parts::faulty_symbols, |found| parts::check_symbols(found)).explained(tr_const!("A function of a part names a symbol that the project does not have, such as one of another project or a deleted one, or one with another number of connection points. The function is placed with the built-in symbol of its kind instead. Fix: choose another symbol for the function in the parts management, or bring the symbol into the project.")),
        reading("mounting_pages", tr_const!("Mounting layout pages"), &[Area::Pages, Area::Rest], |prj, _| check_layout(prj)).explained(tr_const!("A mounting layout page shows an enclosure that was deleted or renamed, or a device of the schematic is not placed in the panel layout yet. Fix: give the page an existing enclosure or delete it; place the device in the panel layout if it belongs there.")),
        reading("busbars", tr_const!("Busbar systems"), &[Area::Pages, Area::Rest, Area::Netlist], |prj, rd| openecraft_core::panel::busbars::problems(prj, rd.netlist())).explained(tr_const!("A device sits on a busbar system it is not made for (another centre distance of the bars, or it does not reach all bars), or the bars join more conductors than they are and make a short circuit. Fix: choose a part or an adapter for the system, move the device, or correct the connections to the bars.")),
        reading("wires", tr_const!("Cables and wire numbers"), &[Area::Pages, Area::Rest, Area::Netlist, Area::Open, Area::Connections], |prj, rd| check_wires(prj, rd.netlist(), rd.open(), rd.connections())).explained(tr_const!("The data of cables and wires contradicts itself: a cable without a tag or length, defined twice or unknown, a core that the cable does not have or that several connections use, or wire numbers that differ within a connection or repeat over several potentials. Fix: correct the cable or core at the wire named, enter the length of the cable, or number the connections again.")),
        reading("potentials", tr_const!("Potential definitions"), &[Area::Pages, Area::Rest, Area::Netlist, Area::Open], |prj, rd| check_potentials(prj, rd.netlist(), rd.open())).explained(tr_const!("A potential is not defined or defined twice, a wire differs in colour or cross-section from the definition of its potential, green-yellow is not used for the protective conductor alone, or a consumer is connected to two potentials that do not go together by their counter potentials. Fix: define the potential once in the Potentials pane, set the colour or cross-section of the wire back to that of the potential, or change the definition, and connect the consumer to a counter potential or name it in the definition.")),
        reading("plugs", tr_const!("Plugs"), &[Area::Pages, Area::Rest], |prj, _| openecraft_core::plugs::problems(prj).into_iter().map(|(message, target)| Issue::plain(Severity::Warning, message, target)).collect()).explained(tr_const!("A pin of a plug is placed more than once, the plug has more pins than its parts, or its counterpart is no plug, does not exist, is of the same side (both male or both female) or is not coupled back to it. Fix: give the pin another designation, choose a part with enough pins, correct the side in the definition, or couple the two plugs with each other.")),
        reading("connectors", tr_const!("Connector pin-outs and flat cables"), &[Area::Pages, Area::Rest, Area::Connections], |prj, rd| openecraft_core::pinout::problems(prj, rd.connections())).explained(tr_const!("A connector uses a pin its part does not have, or a flat cable does not fit its connector: another number of cores, or a core on another pin than its own. Fix: correct the pin designation, choose a fitting part, or connect the cores in the order of the pins.")),
        reading("terminal_strips_and_plc", tr_const!("Terminal strips and PLC addresses"), &[Area::Pages, Area::Rest, Area::Layout, Area::Netlist], |prj, rd| check_strips_and_plc(prj, rd.netlist())).explained(tr_const!("A jumper of a terminal strip joins no terminals, ends at one that is not on the strip or does not fit the terminal, or a PLC address or symbolic address is used more than once. Fix: set the jumper again in the strip window, and give each PLC point an address of its own.")),
        reading("plc_hardware", tr_const!("PLC hardware"), &[Area::Pages, Area::Rest], |prj, _| openecraft_core::plc_hw::problems(prj)).explained(tr_const!("The hardware of the PLC does not add up: a card, station, rack, port or bus connection names something that does not exist, a slot or address is taken twice, or a card has more points than its module. Fix: correct the station, rack, slot, address or bus connection of the card or station named.")),
        reading("duct_fill", tr_const!("Duct fill levels"), &[Area::Layout, Area::DuctFill], |prj, rd| check_duct_fill(prj, rd.duct_fill())).explained(tr_const!("The wires laid through a cable duct take more of its cross-section than its limit allows. Fix: choose a larger duct, lead wires through another duct, or change the limit of the duct.")),
        reading("climate", tr_const!("Enclosure climate"), &[Area::Pages, Area::Rest], |prj, _| check_climate(prj)).explained(tr_const!("The power loss of the devices heats the enclosure above the highest temperature set for it. Fix: add the ventilation or cooling the message names, choose a larger enclosure, or correct the power loss of the parts and the ambient temperature.")).local(),
        reading("temperature_rise", tr_const!("Temperature-rise verification (IEC 61439-1)"), &[Area::Pages, Area::Rest], |prj, _| openecraft_core::climate::rise::problems(prj)).explained(tr_const!("The verification of the temperature rise by calculation (IEC 61439-1) fails or does not apply to the assembly: the power loss is above what the enclosure gives off, or the air at a device gets warmer than it may. Fix: reduce the power loss, choose a larger or ventilated enclosure, move the device lower, or verify the assembly by test.")),
        Check::declared("enclosure_models", tr_const!("Maker's enclosure models"), |prj| (prj.layout.enclosures.clone(), prj.parts.clone(), prj.pages.iter().map(|pg| pg.kind).collect::<Vec<_>>()), |(enclosures, parts, kinds)| check_enclosure_models(&Project { layout: openecraft_core::model::Layout { enclosures: enclosures.clone(), ..Default::default() }, parts: parts.clone(), pages: kinds.iter().map(|k| openecraft_core::model::Page::new(0, "1", "", *k)).collect(), ..Project::default() })).explained(tr_const!("The 3D model of the enclosure part has another size than the enclosure in the layout, so the 3D view shows plain walls instead. Fix: set the enclosure to the size of the part, or choose the part of the size drawn.")).local(),
        reading("conflicting_definition_points", tr_const!("Definition points that contradict each other"), &[Area::Pages, Area::Rest, Area::Open, Area::Connections], |prj, rd| {
            let mut v = openecraft_core::conndef::conflicts(prj, rd.open());
            v.extend(openecraft_core::conndef::drawn_plans(prj, rd.connections()));
            v.extend(openecraft_core::conndef::lost_orders(prj, rd.open()));
            v
        }).explained(tr_const!("Two definition points on one connection give it different values, or a point plans a connection that is drawn by now, so its values are not read, or the wiring order of a net names a connection point that left it. Fix: delete one of the points, give both the same values, or set the wiring order again.")),
        reading("wiring_order", tr_const!("Wiring order of nets"), &[Area::Pages, Area::Rest, Area::Layout, Area::Printing, Area::Open, Area::Connections], |prj, rd| [openecraft_core::panel::shorten::unordered(prj, rd.open(), rd.connections()), openecraft_core::conndef::changed_released(prj, rd.open())].concat())
            .explained(tr_const!("A rule says how the net is wired, but its order cannot be worked out: a device is not placed in the panel layout, or the device the rule puts first is not on the net. The net is wired in the order of the drawing. Fix: place the device and work out the order again, change the rule, or set the wiring order of the net by hand. A net on released pages has other connection points than at its release: start a revision for its pages, or bring the connection points back.")),
        reading("cable_cores", tr_const!("Cable cores and shields"), &[Area::Pages, Area::Rest, Area::Open, Area::Connections], |prj, rd| check_cable_cores(prj, rd.open(), rd.connections())).explained(tr_const!("The core table of a cable does not fit the cable or the schematic: data for a core the cable does not have, a core that carries a connection no longer drawn, or a connection carried by several cores. Fix: assign the cores of the cable again, or remove the core or shield that is left over.")),
        reading("core_count_mismatch", tr_const!("Cores against the cable part"), &[Area::Rest], |prj, _| check_core_count(prj)).explained(tr_const!("The cable has another number of cores than its part names: a core was added or removed by hand, or the part was changed in the parts database. Fix: select the part again (select_line or apply_cable_part), or correct the cores of the cable.")),
        reading("cable_voltage", tr_const!("Rated voltage of cables"), &[Area::Pages, Area::Rest, Area::Connections], |prj, rd| openecraft_core::cable_voltage::problems(prj, rd.connections())).explained(tr_const!("A cable carries a potential of a higher voltage than it is rated for. The rated voltage is that entered at the cable, else that of its part. Fix: choose a cable for the voltage, correct its rated voltage or that of the potential; where data is missing, enter it.")),
        reading("orphan_definition_point", tr_const!("Definition points on no line"), &[Area::Pages, Area::Rest], |prj, _| check_orphan_points(prj)).explained(tr_const!("A connection definition point gives a wire its data (cross-section, colour, number) only where it sits on the wire. This one sits on no wire, so its data is not used. Fix: move it onto its wire, or delete it.")),
        reading("connection_symbols", tr_const!("Connection symbols"), &[Area::Pages, Area::Rest, Area::Open], |prj, rd| openecraft_core::netlist::junctions::problems(prj, rd.open())).explained(tr_const!("A T-junction, corner, crossing or bridge does not fit the wires at it, lies on another one, or leads the connection in a loop. Its direction is then not used. Fix: turn or move the symbol so that each of its arms meets a wire, or delete it.")),
        reading("continuous_connections", tr_const!("Continuous connections of splices"), &[Area::Pages, Area::Rest], |prj, _| openecraft_core::netlist::junctions::idle_passages(prj)).explained(tr_const!("A pair of the continuous connections of a splice has no effect, so its wires end at the splice instead of running through it: the splice has no connection point of that designation, a point is in two pairs, or the device is no splice. Fix: write each pair with the designations of two connection points of the splice, such as 1:2, or delete it.")),
        reading("cable_definitions", tr_const!("Cable definitions"), &[Area::Pages, Area::Rest], |prj, _| openecraft_core::cabledef::problems(prj)).explained(tr_const!("A cable definition line has no cable, names an unknown one, crosses no wire, or crosses more wires than the cable has free cores. Fix: select the cable of the line, draw the line across the wires, or choose a cable with more cores.")),
        reading("cable_sizing", tr_const!("Cable sizing"), &[Area::Pages, Area::Rest, Area::Netlist, Area::Open, Area::Connections], |prj, rd| openecraft_core::sizing::problems(prj, rd.netlist(), rd.open(), rd.connections(), &rated_bars(prj, rd.netlist()))).explained(tr_const!("A wire or cable carries less than its protective device lets through, or its voltage drop is above the limit. Fix: choose a larger cross-section or a smaller protective device, shorten the cable, or correct its length and installation conditions.")),
        reading("short_circuit", tr_const!("Short circuit and disconnection"), &[Area::Pages, Area::Rest, Area::Netlist, Area::Connections], |prj, rd| openecraft_core::shortcircuit::problems(prj, rd.netlist(), rd.connections())).explained(tr_const!("The protection against short circuit and electric shock does not hold: a device breaks or makes less than the short-circuit current at its place, a fault does not disconnect in time, a cable does not withstand the energy let through, or data is missing. Fix: choose a protective device with a higher breaking capacity, a lower rating or a faster characteristic, a larger cross-section, or a residual current device; enter the missing data of the part.")),
        reading("separation", tr_const!("Internal separation"), &[Area::Pages, Area::Rest, Area::Netlist], |prj, rd| openecraft_core::panel::separation::problems(prj, rd.netlist())).explained(tr_const!("The form of internal separation set for the enclosure asks for busbars, functional units and terminals in compartments of their own, and items share one or lie in the wrong one. Fix: move the item into its compartment, add a partition, or set the form the assembly really has.")),
        reading("assembly_ratings", tr_const!("Assembly ratings (IEC 61439)"), &[Area::Pages, Area::Rest, Area::Netlist, Area::Connections], |prj, rd| openecraft_core::assembly::problems(prj, rd.netlist(), rd.connections())).explained(tr_const!("The ratings declared for the assembly do not fit its supply, its incoming devices, its outgoing circuits or the short-circuit current at its terminals, or no short-circuit rating is declared. Fix: correct the declared ratings, choose an incoming device that limits the current, or build the assembly for the higher rating.")),
        reading("busbar_ratings", tr_const!("Busbar ratings"), &[Area::Pages, Area::Rest, Area::Netlist, Area::Connections], |prj, rd| {
            openecraft_core::shortcircuit::busbar_problems(prj, rd.netlist(), rd.connections(), &openecraft_core::shortcircuit::busbar_systems(prj, rd.netlist()))
        }).explained(tr_const!("A busbar system carries more current than it is rated for, does not withstand the short-circuit current at its place, or has no short-circuit data. Fix: choose larger bars or closer supports, limit the current with a protective device, or enter the withstand data of the system.")),
        reading("loads", tr_const!("Loads and power supplies"), &[Area::Pages, Area::Rest, Area::Netlist], |prj, rd| openecraft_core::loads::problems(prj, rd.netlist())).explained(tr_const!("The loads take more current than the protective device, the supply or the power supply gives, the phases are loaded unevenly, or a consumer has no consumption data. Fix: choose a stronger supply or split the loads, move single-phase loads to another phase, or enter the current or power of the part.")),
        reading("motor_rotation", tr_const!("Phase sequence at motors"), &[Area::Pages, Area::Rest, Area::Netlist], |prj, rd| check_motor_rotation(prj, rd.netlist())).explained(tr_const!("The phases reach U, V and W of the motor in the order of anticlockwise rotation, and no contactor exchanges them. Fix: exchange two of the wires if they are swapped; if the motor is to turn that way, leave them as they are.")),
        reading("emc", tr_const!("EMC"), &[Area::Pages, Area::Rest, Area::Netlist, Area::Connections], |prj, rd| openecraft_core::emc::problems(prj, rd.netlist(), rd.connections())).explained(tr_const!("A rule of electromagnetic compatibility is not kept: a motor cable of a converter or a cable with analogue signals is not shielded, a shield is not connected at both ends, power and signals share a cable, or the supply has no surge protection. Fix: choose a shielded cable, connect its shield, lead the signals in a cable of their own, or add a surge protective device.")),
        reading("safety", tr_const!("Safety functions"), &[Area::Pages, Area::Rest], |prj, _| openecraft_core::safety::problems(prj)).explained(tr_const!("A safety function does not reach the performance level it needs, has no subsystems, or its data is incomplete. Fix: complete the data of its subsystems, choose components or an architecture that reach the level, or correct the level required by the risk assessment.")),
        // The project information: rules of the scope Project check it.
        reading("rule_sets", tr_const!("Rule set verification"), &[Area::Pages, Area::Rest, Area::Info, Area::Netlist, Area::Connections], |prj, rd| openecraft_core::rules::problems(prj, rd.netlist(), rd.connections())).explained(tr_const!("The project does not keep a rule of the rule sets it is verified against; the message gives the rule and its source. Fix: change the object named as the rule asks, or correct or switch off the rule in its rule set if it does not apply here.")),
        reading("fluid_and_process", tr_const!("Fluid power and process"), &[Area::Pages, Area::Rest, Area::Index, Area::Open, Area::Routing], |prj, rd| check_fluid_and_process(prj, rd.index(), rd.open(), rd.routing())).explained(tr_const!("The fluid or process part of the project does not fit: a hose joins different media, sizes or a pressure line with a return, is rated below its operating pressure or ends at an electrical connection point, or the data of a valve or measuring point is incomplete or contradicts the schematic. Fix: correct the connection or the data of the hose, valve or measuring point named.")),
        reading("single_line", tr_const!("Single-line / multi-line"), &[Area::Pages, Area::Rest, Area::Index, Area::Netlist], |prj, rd| {
            openecraft_core::singleline::problems(prj, rd.index(), rd.netlist()).into_iter().map(|(severity, message, target)| Issue::plain(severity, message, target)).collect()
        }).explained(tr_const!("The single-line diagram and the schematic do not show the same: a device or a connection is only in one of them, or the symbols or function texts of a device differ. Fix: add what is missing in the other diagram, or correct the symbol or text in one of them.")),
        reading("wiring_marks", tr_const!("Wiring marks"), &[Area::Rest, Area::Wiring], |prj, rd| check_wiring_marks(prj, rd.wiring())).explained(tr_const!("The workshop marked a wire as wired or reported a problem, and the wire changed since, no longer exists, or the problem is still open. Fix: check the wire in the enclosure, solve the problem, and set its mark again.")),
        reading("twin_ferrules", tr_const!("Twin ferrules"), &[Area::Layout, Area::Ends], |prj, rd| check_twin_ferrules(prj, rd.ends())).explained(tr_const!("A twin ferrule holds two wires of the same cross-section, and at this point one or more than two wires end, or two of different cross-sections. Fix: set single ferrules for the wires, or bring two wires of the same cross-section to the point.")),
        reading("ferrule_sizes", tr_const!("Ferrule sizes"), &[Area::Layout, Area::Ends, Area::Wiring], |prj, rd| check_ferrule_sizes(prj, rd.ends(), rd.wiring())).explained(tr_const!("No ferrule of the colour code set for the project takes the cross-section of a wire, so the ferrule is missing in the bill of materials. Fix: choose a colour code with that size, another termination of the wire end, or another cross-section.")),
        reading("clamp_wires", tr_const!("Wires at connection points"), &[Area::Pages, Area::Rest, Area::Connections], |prj, rd| check_clamp_wires(prj, rd.connections())).explained(tr_const!("More wires end at a connection point than its part takes, or a wire is thinner or thicker than its clamp takes. Fix: lead a wire to another connection point, choose a fitting cross-section, or choose a part with a larger clamp.")),
        reading("terminal_clamps", tr_const!("Wires at terminal clamps"), &[Area::Pages, Area::Rest, Area::Connections, Area::Ends], |prj, rd| check_terminal_clamps(prj, rd.connections(), rd.ends())).explained(tr_const!("More than one wire ends at one clamp of a terminal, and its part does not say how many it takes. Most clamps are made for one wire. Fix: use a terminal with more connection points, a jumper to the next terminal or a twin ferrule, or enter the number of wires at the connection point of the part.")),
        Check::declared("mounting_marks", tr_const!("Mounting marks"), |prj| (prj.layout.enclosures.clone(), prj.mounting_marks.clone()), |(enclosures, marks)| check_mounting_marks(&Project { layout: openecraft_core::model::Layout { enclosures: enclosures.clone(), ..Default::default() }, mounting_marks: marks.clone(), ..Project::default() })).explained(tr_const!("The workshop marked an item as mounted or reported a problem, and the item changed since, no longer exists, or the problem is still open. Fix: check the item in the enclosure, solve the problem, and set its mark again.")),
        // The highest level is a setting: of the project (its information) or of this computer.
        reading("preplanning", tr_const!("Pre-planning"), &[Area::Rest, Area::Info, Area::Index], |prj, rd| openecraft_core::preplanning::issues(prj, rd.index(), openecraft_core::settings::max_planning_level(prj))).explained(tr_const!("A planned device and the schematic have drifted apart: it is not drawn yet, is planned twice, has another part in the schematic, or the device it was refined into was deleted; or its level of detail is above the highest one set. Fix: place the planned device, delete the plan that is left over, or give both the same part.")).comparing(openecraft_core::settings::max_planning_level),
        Check::declared("integration", tr_const!("Enterprise integration"), |prj| (prj.integration.clone(), prj.devices.iter().map(|(t, d)| (t.clone(), d.parts.iter().map(|r| r.number.clone()).collect::<Vec<_>>())).collect::<Vec<_>>()), |(integration, devices)| openecraft_integration::integration::problems(&Project { integration: integration.clone(), devices: devices.iter().map(|(t, nums)| (t.clone(), openecraft_core::model::DeviceData { parts: nums.iter().map(|n| openecraft_core::model::PartRef { number: n.clone(), count: 1, total: false, ..Default::default() }).collect(), ..Default::default() })).collect(), ..Project::default() })).explained(tr_const!("Data from the PLM or PDM system does not fit the project: a part has a status there that should not be used, or a document link names no page or several. Fix: replace the part or have it released in the PLM system, and set the document link of the page again.")),
        Check::declared("foreign_keys", tr_const!("Foreign keys"), foreign_keys_without_object, |keys| check_foreign_keys(keys)).explained(tr_const!("Another system (ERP, PLM) knows an object of the project by a key of its own, and the object was deleted here. The key is kept so that undoing the deletion makes it whole again. Fix: undo the deletion, or remove the foreign key when the other system should forget the object.")),
        Check::declared("record_references", tr_const!("Objects of records"), records_without_object, |fields| check_record_references(fields)).explained(tr_const!("A plugin keeps a record in the project that names an object, and that object was deleted. The record keeps the ID, so that undoing the deletion makes it whole again. Fix: undo the deletion, let the record name another object, or delete the record.")),
        reading("field_wiring", tr_const!("Field wiring"), &[Area::Field], |_, rd| rd.field().issues.clone()).explained(tr_const!("The plant layout cannot carry its cables as planned: a cable finds no way or a device has no place, a tray is too full or carries power beside signals, a gland or drag chain does not fit its cable, or an item is not bonded. Fix: place the device, complete or enlarge the segments of the way, choose a fitting accessory, or add the bonding conductor.")),
        reading("buildings", tr_const!("Buildings, levels and shafts"), &[Area::Pages, Area::Rest], |prj, _| openecraft_core::panel::buildings::problems(prj)).explained(tr_const!("The building does not fit together: levels, rooms or shafts overlap or have no valid size, something stands in a shaft, outside the plot or above a sloped ceiling, a stair is uncomfortable, or a roof window, PV array, earth electrode or lightning protection does not fit the building. Fix: correct the place or size of the object named in the message.")),
        reading("installation", tr_const!("Installation circuits"), &[Area::Pages, Area::Rest, Area::Netlist, Area::Connections, Area::Routing], |prj, rd| openecraft_core::installation::problems(prj, rd.netlist(), rd.connections(), Some(&|k: &str| rd.routing().routed_length(k)))).explained(tr_const!("A circuit of the building installation does not hold: its cable carries less than the protective device lets through, its voltage drop is above the limit, or devices of the circuit are not placed or not drawn. Fix: choose a larger cross-section or a smaller protective device, shorten the circuit, or place the missing devices in a room and on the schematic.")),
        reading("knx", tr_const!("KNX bus: individual addresses, lines and bus current"), &[Area::Pages, Area::Rest, Area::Parts], |prj, _| openecraft_core::knx::problems(prj)).explained(tr_const!("Every KNX device needs an individual address of its own (area.line.device), and every line a KNX power supply that gives at least the bus current its devices draw (10 mA where the part data states none). A line segment takes 64 devices. Fix: set the bus address of the device (the command number_knx_addresses numbers a line), add a power supply or a line repeater.")),
        // The project information: a rule of a profile of the scope Project checks it.
        reading("grid_operator", tr_const!("Grid operator rules"), &[Area::Pages, Area::Rest, Area::Info], |prj, _| openecraft_core::grid::problems(prj)).explained(tr_const!("The meter cabinet or the supply does not keep the connection rules of the grid operator chosen for the project; the message gives the source of the rule. Fix: change the meter cabinet or supply as the rule asks, or choose the grid operator of the site. Compare the rules with the current documents of the operator before you order.")),
        reading("routing_3d", tr_const!("3D routing"), &[Area::Routing], |_, rd| check_routing(rd.routing())).explained(tr_const!("A wire, cable or tube finds no way through the enclosure in 3D, or a frozen route changed its length. The way needs free space for its thickness and room to bend with its radius. Fix: move its ends or the items in the way, add a duct or a routing path, or choose a thinner line; release a frozen route to route it anew.")),
        reading("route_rules", tr_const!("Routing rules"), &[Area::Pages, Area::Rest, Area::Connections, Area::Wiring, Area::Routing], |prj, rd| if prj.layout.route_rules.is_empty() { Vec::new() } else { openecraft_core::routing3d::manual::rule_problems(prj, rd) }).explained(tr_const!("A routing rule leads a wire, or all wires and cables it applies to, through cable ducts and routing paths or round them. A step is skipped where its duct or path is gone, closed, does not admit them or lies on no way of theirs; the other steps still hold. Fix: change or remove the rule, or open the way.")),
        reading("door_crossings", tr_const!("Door crossings"), &[Area::Rest], |prj, _| openecraft_core::panel::crossings::problems(prj)).explained(tr_const!("A door crossing is where wires, cables and tubes cross the hinge of a door leaf. It has to lie on a leaf that exists, within its height and beside the other crossings of the leaf. Fix: move, narrow or remove the crossing, or give it another leaf.")),
        reading("drilling_data", tr_const!("Drilling data"), &[Area::Layout, Area::Parts], |prj, _| panel::drilling_problems(prj)).explained(tr_const!("A device or accessory is screwed onto a sheet, but its part states no mounting holes, or a device sits in the door and its part states no cutout. The drilling pattern and the programs of the machines then assume two holes in opposite corners, or a cutout of its outline (Ø 22.5 mm for command and signal devices), which may not fit. Fix: enter the mounting holes or the cutout of the part from the maker's drawing, or switch Machining off for the item and make them by hand.")),
        reading("structure", tr_const!("Structure identifiers"), &[Area::Pages, Area::Rest], |prj, _| {
            let mut v: Vec<Issue> = openecraft_core::structure::problems(prj).into_iter().map(|message| Issue::plain(Severity::Warning, message, None)).collect();
            v.extend(openecraft_core::structure_boxes::problems(prj));
            v
        }).explained(tr_const!("A structure identifier is not defined or contains a sign with a meaning of its own, a structure box or region is not valid, or a device inside one has another structure than it. Fix: define the identifier in the structure management or correct it, correct the box or region, or move the device or give it the structure of the box.")),
        reading("open_tags", tr_const!("Tags still to be numbered"), &[Area::Pages, Area::Rest], |prj, _| check_open_tags(prj)).explained(tr_const!("A device or a cable has a tag with a question mark, or a device has no tag: it was placed or pasted to be numbered later, and no report lists a device without a tag. Fix: run the device numbering or the cable numbering for them, or give it a tag by hand.")),
        Check::declared(
            "irregular_tags",
            tr_const!("Irregular tags of devices, cables and harnesses"),
            |prj| (prj.names.clone(), prj.cables.iter().map(|c| (c.id, c.tag.clone())).collect::<Vec<_>>(), prj.harnesses.iter().map(|h| (h.id, h.tag.clone())).collect::<Vec<_>>(), prj.structures.segments.clone()),
            |(ids, cables, harnesses, segments)| {
                let cables = cables.iter().map(|(id, tag)| openecraft_core::model::Cable { id: *id, tag: tag.clone(), ..Default::default() }).collect();
                let harnesses = harnesses.iter().map(|(id, tag)| openecraft_core::model::harness::Harness { id: *id, tag: tag.clone(), ..Default::default() }).collect();
                openecraft_core::names::problems(&Project { names: ids.clone(), cables, harnesses, structures: openecraft_core::model::structure::Structures { segments: segments.clone(), ..Default::default() }, ..Project::default() })
            },
        )
        .explained(tr_const!("The tag of a device, cable or harness is not made of a structure and a name as the project writes them, so it is kept as it was typed and does not follow a change of the structure. Fix: write the tag with its structure identifiers and name in the order of the project; if it is meant to be so, nothing has to be done.")),
        reading("tag_adoption", tr_const!("Adopted tags"), &[Area::Pages, Area::Rest, Area::Info], |prj, _| openecraft_core::adoption::problems(prj)).explained(tr_const!("A function takes its tag from its neighbour in the search direction, but none lies there, or the neighbour has another tag now. The function keeps the tag it had. Fix: move it beside its device, use Adopt tag in its properties, or type its tag so that it is its own.")).comparing(|prj| openecraft_core::settings::resolve(prj, openecraft_core::settings::SEARCH_DIRECTION).0),
        Check::declared("representation_types", tr_const!("Representation types"), of_inactive_types, |found| check_representation_types(found)).explained(tr_const!("A device is drawn with a symbol of a representation type that is not active in this project. Fix: activate the representation type in the project settings, or replace the symbol by one of an active type.")),
        reading("bill_numbers", tr_const!("Position numbers of the bill of materials"), &[Area::PagesRead, Area::Rest, Area::Layout, Area::Parts, Area::IndexRead, Area::Connections, Area::Ends, Area::Wiring, Area::Routing], |prj, rd| {
            // Most projects have none: nothing is counted for them.
            if prj.bill_numbers.is_empty() { Vec::new() } else { check_bill_numbers(prj, rd.index(), rd, rd.ends()) }
        }).explained(tr_const!("The project keeps position numbers for the bill of materials, but a part of it has none, or several parts have the same, so a list that names parts by their position is ambiguous. Fix: number the parts without a number in the pane Bill of materials, or change one of the numbers there.")),
        reading("monitored_parts", tr_const!("Monitored parts"), &[Area::PagesRead, Area::Rest, Area::Layout, Area::Parts, Area::IndexRead, Area::Connections, Area::Ends, Area::Wiring, Area::Routing], |prj, rd| crate::monitored::problems(prj, rd.index(), rd, rd.ends())).explained(tr_const!("The project has a list of the parts it is meant to use, and it uses a part more often than allowed, has some of it still to place, or uses a part that is not on the list. Fix: remove or exchange the surplus part, or change the number allowed in the pane Monitored parts; what is still to be used is a note until the project is finished.")),
        reading("page_numbers", tr_const!("Page numbers used more than once"), &[Area::Pages, Area::Rest], |prj, _| check_page_numbers(prj)).explained(tr_const!("Two pages have the same name, so a cross reference or an interruption point that names a page cannot tell them apart. Fix: rename or renumber one of the pages.")),
        Check::declared("plot_frame_areas", tr_const!("Path areas of the plot frames"), frames_with_areas, |frames| check_plot_frame_areas(frames)).explained(tr_const!("The path areas of a plot frame say where its columns and rows are. An area that overlaps another gives a position two designations, one outside the border lies where no path is, and one without width or height holds no position. Fix: correct the edges and sizes of the areas in the plot frame tab, or set the frame back to even columns and rows.")),
        reading("interruption_directions", tr_const!("Directions of interruption points"), &[Area::Pages, Area::Rest, Area::Index], |prj, rd| check_interruption_directions(prj, rd.index())).explained(tr_const!("An interruption point continues a connection on another page by its name. A point set to outgoing needs a point of the same name set to incoming on a later page, and the other way round. Fix: correct the name or the direction of the point, or add the missing point on the other page.")),
        Check::declared("form_contents", tr_const!("Placeholders and columns of the forms"), form_contents::contents, form_contents::problems).explained(tr_const!("A title block, a plot frame, the stamp or a report form names a placeholder or a column that does not exist, mostly a misspelt one or one of another report. The placeholder is printed as it is written, the column is left out, and a filter or sort order by it does nothing. The same check finds devices and cables that name a report scheme no report has. Fix: correct the name in the form, or choose another scheme.")),
        reading("letter_codes", tr_const!("Letter codes of the device tags"), &[Area::Pages, Area::Rest], |prj, _| openecraft_core::letter_codes::problems(prj)).explained(tr_const!("The letter code of a device tag does not fit the class of its symbol in the letter code standard of the project, or the class does not exist there. Fix: change the letters of the tag, correct the class of the symbol, or choose the standard the project uses.")),
        Check::declared("translations", tr_const!("Project languages"), openecraft_core::translation::missing_counts, |counts| check_translations(counts)).explained(tr_const!("Texts of the project have no translation in one of its languages; pages and reports show them in the source language. Fix: translate the texts, or remove the language from the project languages.")),
        reading("harnesses", tr_const!("Harnesses"), &[Area::Pages, Area::Rest, Area::Connections, Area::Open, Area::Wiring, Area::Routing], |prj, rd| check_harnesses(prj, rd)).explained(tr_const!("A harness does not fit the schematic or its own topology: a wire no longer exists, a segment or connector is at no node, a wire finds no way through the segments, or a bend is tighter than the bundle allows. Fix: assign the wires of the harness again, complete the segments and nodes, or widen the bend.")),
        reading("open_wire_ends", tr_const!("Open wire ends"), &[Area::Pages, Area::Rest, Area::Open], |prj, rd| check_open_wire_ends(prj, rd.open())).explained(tr_const!("A wire ends inside the drawing area without reaching a connection point, another wire or an interruption point, so that end connects nothing. Ends near the left and right border are not reported. Fix: extend the wire to the connection point it is meant for, or delete the loose end.")),
        reading("readability", tr_const!("Readability of the pages"), &[Area::Pages, Area::Parts, Area::Rest, Area::Forms, Area::Template, Area::Info, Area::Printing, Area::Index, Area::Netlist, Area::Open], |prj, rd| {
            check_readability(prj, rd.index(), rd.netlist(), rd.open())
        }).explained(tr_const!("A text is hard to read in print: it overlaps another text, a symbol or a wire, runs into the title block or out of the drawing area, or is smaller than the least height set. Fix: move or turn the text, shorten it, or make it larger."))
        .on_pages(|prj, an, pages| {
            let limits = readability_limits(prj);
            let cored = openecraft_core::netlist::CoredPages::new(prj, &an.netlist, &an.open);
            Ok(pages.iter().flat_map(|p| readability_on(prj, &an.index, &an.netlist, &an.open, &cored, *p, limits, None)).collect())
        })
        .comparing(readability_limits),
        reading("moved_lines", tr_const!("Lines left by a move"), &[Area::Pages, Area::Rest], |prj, _| check_moved_lines(prj)).explained(tr_const!("A symbol was moved and one of its lines could not follow, so a connection point lost its line or a line ends where the symbol was. Fix: draw the line to the connection point again, or delete the piece that is left.")),
        Check::declared("expensive_formats", tr_const!("Expensive formats"), |prj| prj.property_db.clone(), check_expensive_formats).explained(tr_const!("The format of a property takes many steps to evaluate, which slows down every page and report that shows it. Fix: shorten the format, for example by fewer nested lists and conditions, or show the property in fewer places.")),
        Check::declared("standards", tr_const!("Items from standards further down the list"), |prj| (prj.standards.clone(), used_library_keys(prj), lost_choices(prj), openecraft_core::symlib::other_than_shipped(prj), openecraft_core::props::placed_otherwise(prj)), |(standards, used, lost, symbols, placed)| {
            let mut found = check_lost_choices(lost);
            found.extend(check_own_symbols(symbols, used));
            found.extend(check_placed_otherwise(placed));
            found.extend(check_standards(&Project { standards: standards.clone(), ..Project::default() }, used));
            found
        }).explained(tr_const!("The project uses an item (a symbol, title block, form, plot frame or scheme) from a standard that is not the first one in its list to have such an item, a scheme chosen in the project is in none of its standards any more, a symbol of a standard differs from the shipped one it replaces in more than the drawing, or symbols show other texts than their property arrangement. Fix: replace the item by that of the standard further up or change the order of the standards; choose another scheme or restore its file; compare the symbol with the shipped one and check its wires; place the arrangement again.")),
        Check::declared("item_numbers", tr_const!("Item numbers of the project's symbols and function definitions"), |prj| (openecraft_core::item_numbers::schemes(prj), openecraft_core::item_numbers::stored(prj)), |(schemes, found)| openecraft_core::item_numbers::problems(schemes, found)).explained(tr_const!("A symbol or function definition of the project keeps an item number that does not fit the numbering scheme of its kind, that another item of its kind has, or whose connection points segment differs from its connection points. Fix: give it another number with set_item_number, or correct its connection points.")),
        reading("symbol_inputs", tr_const!("Inputs of symbols"), &[Area::Pages, Area::Rest], |prj, _| openecraft_core::symbol_inputs::problems(prj)).explained(tr_const!("A symbol draws by its inputs, such as the number of outlets of a socket. A placed symbol gives an input no value although it has no default, or a value the input does not take, or a condition of the symbol does not work. Everything that depends on it is drawn, so that no connection point goes missing. Fix: set the value in the properties of the placed symbol, or correct the input or condition in the symbol editor.")),
        Check::declared("macro_values", tr_const!("Values of placed macros"), openecraft_core::macro_boxes::problems, |found| found.clone()).explained(tr_const!("A placed macro with parameters has a value the macro does not take, values of a combination it does not have any more, or a symbol that was deleted from the page; or the project does not have the macro. It cannot be changed with other values, or is not drawn whole. Fix: give it other values with set_macro_values, insert it anew, or remove the macro box so that its items are ordinary ones.")),
        Check::declared("configurations", tr_const!("Pages of the configurations"), openecraft_core::config::instances::behind, |found| check_configurations(found)).explained(tr_const!("A configuration has other values, a newer macro or other components than its pages were generated with, or a rule of a component fails, so that its page is not generated. Fix: run generate_configuration, with dry_run to see first what it does; correct the rule of a component that fails in its macro.")),
        Check::declared("values_at_disallowed_levels", tr_const!("Property values at levels no longer allowed"), openecraft_core::properties::disallowed_values, |found| check_disallowed_values(found)).explained(tr_const!("The definition of a property was narrowed to fewer levels, but values set before stay at a level it no longer allows. They no longer apply and cannot be changed; they apply again when the level is allowed again. Fix: remove them, or allow the level in the property definition again.")),
        Check::declared("property_arrangements", tr_const!("Property arrangements"), |prj| (prj.property_db.clone(), prj.scheme_usage_everywhere(), prj.library_ids.get(openecraft_core::props::KIND).cloned().unwrap_or_default()), |(db, used, ids)| db.unused_schemes(used, &|name| ids.get(name).cloned().unwrap_or_else(|| Project::derived_library_id(openecraft_core::props::KIND, name))).into_iter().map(|s| openecraft_core::issue!(Severity::Info, None, "Property arrangement {} is not used", s.name).fixed_by(quick_fix(tr_const!("Delete the property arrangement {} from the project"), &[&s.name], "delete_property_scheme", json!({ "name": s.name })))).collect()).explained(tr_const!("No object of the project uses this property arrangement. Fix: assign it where it is needed, or delete it from the project.")),
    ];
    checks.into_iter().map(|c| { let (trade, kinds, reason) = (trade_of(&c.name), kinds::of(&c.name), unfixed::of(&c.name)); Check { stored: true, ..c.of_trade(trade).explain_kinds(kinds).without_fix(reason) } }).collect()
}

/// The connection definition points on no line, each with a quick fix that deletes it unless its page is released.
fn check_orphan_points(prj: &Project) -> Vec<Issue> {
    let fixed = |found: Issue| {
        let Some((pi, id)) = found.target.filter(|t| prj.page_editable(&prj.pages[t.0])) else { return found };
        match openecraft_core::structure::name_of_page(prj, pi) {
            Some(page) => found.fixed_by(quick_fix(tr_const!("Delete the connection definition point"), &[], "delete_items", json!({ "page": page, "ids": [id] }))),
            None => found,
        }
    };
    openecraft_core::conndef::orphans(prj).into_iter().map(fixed).collect()
}

/// Symbols of devices drawn in a representation type the project does not use
/// ([`openecraft_core::representation::ACTIVE_TYPES`], which may come from the settings of this computer): page, id, tag and type.
fn of_inactive_types(prj: &Project) -> Vec<(usize, u64, String, &'static str)> {
    use openecraft_core::representation::{is_active, symbol_type, TYPES};
    let inactive: Vec<&str> = TYPES.iter().filter(|ty| ty.has_function && !is_active(prj, ty)).map(|ty| ty.key).collect();
    if inactive.is_empty() {
        return Vec::new();
    }
    let mut v = Vec::new();
    for (pi, s) in prj.pages.iter().enumerate().flat_map(|(pi, pg)| pg.symbols.iter().map(move |s| (pi, s))).filter(|(_, s)| !s.tag.is_empty() && !s.is_cable_symbol()) {
        let ty = symbol_type(prj, pi, &s.sym);
        if inactive.contains(&ty.key) && prj.symbol(&s.sym).is_some_and(|d| d.func.has_tag()) {
            v.push((pi, s.id, s.tag.clone(), ty.key));
        }
    }
    v
}

fn check_representation_types(found: &[(usize, u64, String, &'static str)]) -> Vec<Issue> {
    found.iter().map(|(page, id, tag, ty)| openecraft_core::issue!(Severity::Warning, Some((*page, *id)), "{}: the representation type {} is not active in this project", tag, ty).discriminated(*ty)).collect()
}

/// The plot frames of the project with path areas of their own, each with the first page that uses it.
fn frames_with_areas(prj: &Project) -> Vec<(PlotFrame, Option<usize>)> {
    let frames = prj.resolved_items("plot_frame", |s| s.plot_frame);
    let used = |name: &str| (0..prj.pages.len()).find(|&pi| openecraft_core::frame::page_frame_name(prj, pi) == name);
    frames.into_iter().filter(|f| !f.column_areas.is_empty() || !f.row_areas.is_empty()).map(|f| (f.clone(), used(&f.name))).collect()
}

/// Path areas of plot frames that overlap one another, lie outside the border or have no size.
fn check_plot_frame_areas(frames: &[(PlotFrame, Option<usize>)]) -> Vec<Issue> {
    const EPS: f32 = 0.01;
    let mut v = Vec::new();
    for (f, page) in frames {
        let (name, target, b) = (openecraft_core::frame::display_name(&f.name), page.map(|pi| (pi, 0)), f.border());
        for (columns, areas, (lo, hi)) in [(true, &f.column_areas, (b.min.x, b.max.x)), (false, &f.row_areas, (b.min.y, b.max.y))] {
            let label = |i: usize| if columns { f.column_labels.label(i) } else { f.row_labels.label(i) };
            for (i, &[at, size]) in areas.iter().enumerate() {
                if size.is_nan() || size <= 0.0 {
                    v.push(if columns { openecraft_core::issue!(Severity::Warning, target, "Plot frame {}: column {} has no width", name, label(i)) } else { openecraft_core::issue!(Severity::Warning, target, "Plot frame {}: row {} has no height", name, label(i)) });
                    continue;
                }
                if at < lo - EPS || at + size > hi + EPS {
                    v.push(if columns { openecraft_core::issue!(Severity::Warning, target, "Plot frame {}: column {} lies outside the border", name, label(i)) } else { openecraft_core::issue!(Severity::Warning, target, "Plot frame {}: row {} lies outside the border", name, label(i)) });
                }
                for (j, &[at2, size2]) in areas.iter().enumerate().skip(i + 1) {
                    if size2 > 0.0 && at < at2 + size2 - EPS && at2 < at + size - EPS {
                        v.push(if columns { openecraft_core::issue!(Severity::Warning, target, "Plot frame {}: columns {} and {} overlap", name, label(i), label(j)) } else { openecraft_core::issue!(Severity::Warning, target, "Plot frame {}: rows {} and {} overlap", name, label(i), label(j)) });
                    }
                }
            }
        }
    }
    v
}

/// Pages whose full name (designation and number, `Project::page_full_name`) a page before them has: cross
/// references and the pages a name finds cannot tell them apart. Pages of different designations may share a number.
fn check_page_numbers(prj: &Project) -> Vec<Issue> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut v = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        let full = prj.page_full_name(pg);
        if !seen.insert(full.clone()) {
            let found = openecraft_core::issue!(Severity::Warning, Some((pi, 0)), "Page name {} is used more than once: cross references are ambiguous", full).about([pg.id]).discriminated("");
            v.push(if pg.locked { found } else { found.fixed_by(quick_fix(tr_const!("Give the page the next free page number"), &[], "renumber_page", json!({ "id": pg.id }))) });
        }
    }
    v
}

/// Interruption points that run from page to page ([`InterruptionMode::Chain`]) against their direction: one set to
/// incoming on the first page of its name or to outgoing on the last, and one whose next (or previous) page of the
/// name has no point that comes in (goes out) there, so that it refers to points of its own direction
/// ([`openecraft_core::index::chain_targets`]).
fn check_interruption_directions(prj: &Project, idx: &Index) -> Vec<Issue> {
    use openecraft_core::index::{chain_pages, chain_targets};
    if prj.xref.interruptions != InterruptionMode::Chain {
        return Vec::new();
    }
    let mut v = Vec::new();
    for name in idx.interruptions.keys().filter(|name| !idx.star_sources.contains_key(*name)) {
        let all = idx.interruption_points(prj, name);
        let pages = chain_pages(&all);
        let (first, last) = (pages[0], pages[pages.len() - 1]);
        if first == last {
            continue;
        }
        for (at, l) in all.iter().enumerate() {
            let Some(s) = prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id) else { continue };
            let target = Some((l.page, l.sym_id));
            let set = openecraft_core::references::chain_direction(prj, s);
            // On the first and the last page of a name only one direction is possible.
            let turned = |found: Issue, text: &'static str, direction: &str| {
                let values = json!({ (openecraft_core::references::DIRECTION_PROPERTY): direction });
                if prj.pages[l.page].locked { found } else { found.fixed_by(quick_fix(text, &[], "set_properties", json!({ "object": format!("function:{}", s.id), "values": values }))) }
            };
            if l.page == first && set == Some(false) {
                let found = openecraft_core::issue!(Severity::Warning, target, "Interruption point '{}' is set to incoming, but no earlier page has a point of its name", s.label).discriminated("");
                v.push(turned(found, tr_const!("Set the interruption point to outgoing"), "Outgoing"));
                continue;
            }
            if l.page == last && set == Some(true) {
                let found = openecraft_core::issue!(Severity::Warning, target, "Interruption point '{}' is set to outgoing, but no later page has a point of its name", s.label).discriminated("");
                v.push(turned(found, tr_const!("Set the interruption point to incoming"), "Incoming"));
                continue;
            }
            let (there, other_way) = chain_targets(prj, &all, at);
            if let Some(t) = there.first().filter(|_| !other_way) {
                let page = &prj.pages[t.page].name;
                let found = if pages.iter().position(|p| *p == t.page) > pages.iter().position(|p| *p == l.page) {
                    openecraft_core::issue!(Severity::Warning, target, "Interruption point '{}' goes on at page {}, where no point of its name comes in", s.label, page)
                } else {
                    openecraft_core::issue!(Severity::Warning, target, "Interruption point '{}' comes from page {}, where no point of its name goes out", s.label, page)
                };
                v.push(found.about([prj.pages[t.page].id]).discriminated(""));
            }
        }
    }
    v
}

/// Issues of the built-in checks the project enables, named by their check and with the
/// project's settings applied (like the host runs them), errors first.
pub fn run_builtin(prj: &Project, an: &Analysis) -> Vec<Issue> {
    let found = builtin().into_iter().filter(|c| c.runs(prj)).flat_map(|c| {
        (c.run)(prj, an).unwrap_or_default().into_iter().map(move |mut i| {
            i.check = c.name.clone();
            i
        })
    });
    let mut issues = openecraft_core::checks::apply_settings(prj, openecraft_core::frame::with_column_offsets(prj, || found.collect()));
    issues.sort_by_key(|i| i.severity);
    issues
}

/// The library items a standard can hold that the project uses, by kind and key, as far as the
/// check can tell one taken from further down: the plot frames and the title blocks of its pages, the forms, schemes
/// and definitions of its report pages and report blocks, the replacement tables its formats name, the labeling scheme
/// chosen, the numbering schemes of the kinds whose items keep a number, the macros of its macro boxes and configurations. An import scheme or export profile is named by
/// whoever imports or exports, not by the project.
/// 3D macros and page templates are copied where they are used; the plot style table has one key, so the first
/// standard holding it is the one it comes from.
fn used_library_keys(prj: &Project) -> std::collections::BTreeSet<(&'static str, String)> {
    // Pages of one frame, page type and choice take one title block.
    let alike: std::collections::BTreeMap<_, usize> = prj.pages.iter().enumerate().map(|(i, p)| ((openecraft_core::frame::page_frame_name(prj, i), openecraft_core::forms::page_type(p.kind), &p.title_block), i)).collect();
    let title_blocks = alike.into_values().map(|i| ("title_block", openecraft_core::forms::title_block_name(prj, i)));
    let frames = (0..prj.pages.len()).map(|i| ("plot_frame", openecraft_core::frame::page_frame_name(prj, i).to_string()));
    let symbols = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| !s.sym.starts_with(openecraft_core::symlib::PREFIX)).map(|s| ("symbol", s.library_key().to_string()));
    let pages = prj.pages.iter().filter_map(|p| match (&p.kind, &p.report) {
        (PageKind::Report(kind), None) => Some((*kind, "")),
        (PageKind::Report(kind), Some(r)) if r.frozen.is_none() => Some((*kind, r.scheme.as_str())),
        _ => None,
    });
    let reports: std::collections::BTreeSet<_> = pages.chain(prj.report_blocks.iter().map(|b| (b.kind, b.scheme.as_str()))).collect();
    let reports = reports.into_iter().flat_map(|(kind, scheme)| {
        let named = !scheme.is_empty() && prj.library_report_scheme(kind, scheme).is_some();
        let form = if named { ("report_scheme", openecraft_core::model::standards::scheme_key(kind, scheme)) } else { ("report_form", kind.as_str().to_string()) };
        [form, ("report_definition", kind.as_str().to_string())]
    });
    let tables = openecraft_core::block_format::tables::used_global(prj).into_iter().map(|table| ("table", table));
    let labeling = openecraft_core::marking::scheme(prj, None).map(|s| ("labeling_scheme", s.name));
    let numbering = openecraft_core::item_numbers::stored(prj).into_iter().map(|i| ("numbering_scheme", i.kind.to_string()));
    let contained = prj.configuration.instances.iter().flat_map(|i| openecraft_core::macro_class::instances::contained(prj, i)).map(|m| m.name.clone());
    let macros = prj.pages.iter().flat_map(|p| &p.macro_boxes).map(|b| b.name.clone()).chain(contained).map(|name| ("component_class", name));
    let arrangements = prj.scheme_usage().into_keys().map(|name| ("property_scheme", name));
    let (marking, bundled) = (&prj.revision_marking, &prj.scheme_bundles);
    let chosen = [("check_scheme", &prj.check_settings.scheme_id), ("revision_style", &marking.style), ("revision_index_scheme", &marking.index_scheme), ("comparison_scheme", &bundled.comparison), ("import_scheme", &bundled.import)];
    let chosen = chosen.into_iter().filter_map(|(kind, id)| prj.key_of_id(kind, id).map(|key| (kind, key)));
    frames.chain(title_blocks).chain(symbols).chain(reports).chain(tables).chain(labeling).chain(numbering).chain(arrangements).chain(chosen).chain(macros).collect()
}

/// Texts that cannot be read on the pages of the items (schematics, overviews, graphics), one
/// page at a time: a text of one item on a text of another, or on a wire, a line or the
/// graphics of another symbol, in the title block or outside the drawing area, or smaller than
/// the project asks for ([`openecraft_core::render::readability`]). Warnings, one per item and
/// the item it runs into; an error for a text below the least height.
///
/// The longest of the built-in checks in a large project (it draws every page): it ends at the next page once its run is
/// cancelled.
fn check_readability(prj: &Project, idx: &Index, nets: &Netlist, open: &Netlist) -> Vec<Issue> {
    let limits = readability_limits(prj);
    // The contact image of a coil reads the functions of its device.
    let _kept = openecraft_core::properties::keep_device_symbols(prj);
    // A potential runs over every page: its number is found once, not on each of them.
    let numbers = openecraft_core::wirenum::wire_numbers_by_page(prj, open);
    if cancelled() {
        return Vec::new();
    }
    let drawn = openecraft_core::wirenum::numbers_drawn_by_page(prj, open);
    let cored = openecraft_core::netlist::CoredPages::new(prj, nets, open);
    drawn.into_iter().enumerate().take_while(|_| !cancelled()).flat_map(|(page_i, drawn)| readability_on(prj, idx, nets, open, &cored, page_i, limits, Some((&numbers[page_i], drawn.into())))).collect()
}

/// The height of the capitals below which a text is warned of and the least one, and the
/// clearance between texts, mm: settings, whose outer levels are no part of the project.
fn readability_limits(prj: &Project) -> (f32, f32, f32) {
    use openecraft_core::settings::{min_text_height, min_text_height_floor, text_clearance};
    (min_text_height(prj), min_text_height_floor(prj), text_clearance(prj))
}

/// The readability warnings of one page ([`check_readability`]): the entry of a run on some pages.
/// `numbers`: the numbers of the wires of the page and those drawn on it, when known; `cored`: the
/// connections of the cable cores of each page, read with what they need of the project found once for all pages.
#[allow(clippy::too_many_arguments)]
fn readability_on(prj: &Project, idx: &Index, nets: &Netlist, open: &Netlist, cored: &openecraft_core::netlist::CoredPages, page_i: usize, (min_height, floor, clearance): (f32, f32, f32), numbers: Option<(&HashMap<u64, String>, std::sync::Arc<openecraft_core::wirenum::NumbersDrawn>)>) -> Vec<Issue> {
    use openecraft_core::issue;
    use openecraft_core::geom::P;
    use openecraft_core::render::readability::{drawn_with, faults, findings, sheet, Clash, FaultKind};
    let mut v: Vec<Issue> = Vec::new();
    let (numbers, numbers_drawn) = numbers.unzip();
    if let Some(page) = prj.pages.get(page_i).filter(|pg| matches!(pg.kind, PageKind::Schematic | PageKind::Overview | PageKind::Graphic)) {
        let d = drawn_with(prj, idx, nets, open, page_i, &cored.on_page(page_i), numbers_drawn);
        let found = findings(&d, clearance);
        let faults = faults(&d, &sheet(prj, page_i), min_height, floor);
        if found.is_empty() && faults.is_empty() {
            return v;
        }
        // Looked up once per page, not once per finding: a crowded page has many of both. The
        // first of items sharing an id is the one named (collected backwards, it is kept).
        let symbols: HashMap<u64, &SymbolInst> = page.symbols.iter().rev().map(|s| (s.id, s)).collect();
        let wires: HashMap<u64, &Wire> = page.wires.iter().rev().map(|w| (w.id, w)).collect();
        let own;
        let numbers = match numbers {
            Some(n) => n,
            None => {
                own = openecraft_core::wirenum::wire_numbers(prj, open, Some(page_i));
                &own
            }
        };
        let number_of = |w: &Wire| numbers.get(&w.id).cloned().unwrap_or_default();
        let first_text: HashMap<(u64, bool), usize> = d.texts.iter().enumerate().rev().map(|(i, t)| ((t.owner, t.symbol), i)).collect();
        let wire = |(owner, symbol): (u64, bool)| if symbol { None } else { wires.get(&owner).copied() };
        // A symbol by its tag (an interruption point by its name), a wire by its number, any
        // other item by the text it draws; one without any by where the text is.
        let name = |(owner, symbol): (u64, bool), text: Option<usize>, at: P| {
            let tag = symbols.get(&owner).filter(|_| symbol).map(|s| if s.tag.is_empty() { s.label.clone() } else { s.tag.clone() });
            let number = wire((owner, symbol)).map(number_of);
            let drawn_text = text.or_else(|| first_text.get(&(owner, symbol)).copied()).map(|i| quoted(&d.texts[i].text));
            tag.into_iter().chain(number).chain(drawn_text).find(|n| !n.is_empty()).unwrap_or_else(|| openecraft_core::frame::reference(prj, page_i, at))
        };
        // The target holds the page: the same warning can only come twice on one page.
        let mut seen: BTreeSet<(u64, String)> = BTreeSet::new();
        for f in found {
            let (at, t) = (Some((page_i, f.item.0)), &d.texts[f.text]);
            let this = name(f.item, Some(f.text), t.at);
            let place = openecraft_core::frame::reference(prj, page_i, t.at);
            // Which text and what it runs into, not their names or places: the key stays when they are renamed or moved.
            let own = d.texts[..f.text].iter().filter(|o| (o.owner, o.symbol) == f.item).count();
            let by = format!("{own}|{}|{}", f.other.0, u8::from(f.other.1));
            let i = match f.clash {
                Clash::Text => issue!(Severity::Warning, at, "A text of {} overlaps a text of {}", this, name(f.other, f.other_text, t.at)),
                Clash::Near => issue!(Severity::Warning, at, "A text of {} is closer than {} mm to a text of {}", this, clearance, name(f.other, f.other_text, t.at)),
                Clash::Symbol => issue!(Severity::Warning, at, "A text of {} lies on the symbol {}", this, name(f.other, None, t.at)),
                Clash::Line => match wire(f.other).map(number_of).as_deref() {
                    Some("") => issue!(Severity::Warning, at, "A text of {} lies on a wire at {}", this, place),
                    Some(number) => issue!(Severity::Warning, at, "A text of {} lies on wire {}", this, number),
                    None => issue!(Severity::Warning, at, "A text of {} lies on a line at {}", this, place),
                },
            };
            if seen.insert((f.item.0, format!("{:?}", i.text))) {
                v.push(i.discriminated(by));
            }
        }
        for f in faults {
            let (at, t) = (Some((page_i, f.item.0)), &d.texts[f.text]);
            let this = name(f.item, Some(f.text), t.at);
            // Which text of the item, not its name, size or place: the key stays when they change.
            let own = d.texts[..f.text].iter().filter(|o| (o.owner, o.symbol) == f.item).count();
            let i = match f.kind {
                FaultKind::TitleBlock => issue!(Severity::Warning, at, "A text of {} runs into the title block", this),
                FaultKind::Outside => issue!(Severity::Warning, at, "A text of {} leaves the drawing area", this),
                FaultKind::Small => issue!(Severity::Warning, at, "A text of {} is {} mm high, less than {} mm", this, (t.size * 100.0).round() / 100.0, min_height),
                FaultKind::BelowFloor => issue!(Severity::Error, at, "A text of {} is {} mm high, less than the least height of {} mm", this, (t.size * 100.0).round() / 100.0, floor),
            };
            if seen.insert((f.item.0, format!("{:?}", i.text))) {
                v.push(i.discriminated(own.to_string()));
            }
        }
    }
    v
}

/// The first line of a text in quotes, shortened.
fn quoted(text: &str) -> String {
    const MAX: usize = 24;
    let line = text.lines().next().unwrap_or_default().trim();
    if line.chars().count() > MAX {
        format!("\"{}...\"", line.chars().take(MAX).collect::<String>())
    } else {
        format!("\"{line}\"")
    }
}

/// The kinds of what the project chose by library ID and no standard finds any more, each with the number of
/// references: its file was deleted, or a merge took it away. Such a choice no longer applies.
fn lost_choices(prj: &Project) -> Vec<(&'static str, usize)> {
    let lost = |r: &str| !r.is_empty() && openecraft_core::props::scheme(prj, r).is_none();
    let placed: usize = prj.scheme_usage().into_iter().filter(|(r, _)| lost(r)).map(|(_, n)| n).sum();
    let defaults = prj.property_db.symbol_schemes.values().chain(prj.property_db.functions.iter().map(|d| &d.scheme)).filter(|r| lost(r)).count();
    let (marking, bundled) = (&prj.revision_marking, &prj.scheme_bundles);
    let gone = |kind: &str, id: &str| usize::from(!id.is_empty() && prj.scheme_in_use(kind).is_none());
    let chosen = [
        ("property_scheme", placed + defaults),
        ("check_scheme", usize::from(!prj.check_settings.scheme_id.is_empty() && prj.checks().scheme.is_none())),
        ("revision_style", usize::from(!marking.style.is_empty() && prj.revision_style_by_id(&marking.style).is_none())),
        ("revision_index_scheme", usize::from(!marking.index_scheme.is_empty() && prj.revision_index_scheme_by_id(&marking.index_scheme).is_none())),
        ("comparison_scheme", gone("comparison_scheme", &bundled.comparison)),
        ("import_scheme", gone("import_scheme", &bundled.import)),
    ];
    chosen.into_iter().filter(|(_, n)| *n > 0).collect()
}

/// The warnings about them ([`lost_choices`]).
fn check_lost_choices(lost: &[(&'static str, usize)]) -> Vec<Issue> {
    use openecraft_core::issue;
    lost.iter()
        .map(|(kind, n)| match *kind {
            "check_scheme" => issue!(Severity::Warning, None, "The check scheme chosen is in no standard of the project any more and does not apply: choose another one, or restore its file"),
            "revision_style" => issue!(Severity::Warning, None, "The revision style chosen is in no standard of the project any more and does not apply: choose another one, or restore its file"),
            "comparison_scheme" => issue!(Severity::Warning, None, "The comparison scheme chosen is in no standard of the project any more and does not apply: choose another one, or restore its file"),
            "import_scheme" => issue!(Severity::Warning, None, "The import scheme chosen is in no standard of the project any more and does not apply: choose another one, or restore its file"),
            "revision_index_scheme" => issue!(Severity::Warning, None, "The numbering scheme chosen for the revision index is in no standard of the project any more and does not apply: choose another one, or restore its file"),
            _ => issue!(Severity::Warning, None, "{} symbols or defaults of symbols name a property arrangement that is in no standard of the project any more: assign another one, or restore its file", n),
        })
        .collect()
}

/// The symbols whose texts are not those of their arrangement ([`openecraft_core::props::placed_otherwise`]).
fn check_placed_otherwise(placed: &std::collections::BTreeMap<String, usize>) -> Vec<Issue> {
    use openecraft_core::issue;
    let named = |(name, n): (&String, &usize)| issue!(Severity::Info, None, "{} symbols show other texts than their property arrangement {} places: place it again at all symbols using it, which keeps texts changed at a symbol", n, name);
    placed.iter().map(named).collect()
}

/// The placed symbols (`used`) that a standard draws in place of a shipped one and that differ from it in more than the
/// drawing. The commands refuse other points; a file changed by hand or a merge brings them all the same.
fn check_own_symbols(symbols: &[openecraft_core::symlib::OtherThanShipped], used: &std::collections::BTreeSet<(&'static str, String)>) -> Vec<Issue> {
    use openecraft_core::issue;
    let mut out = Vec::new();
    for d in symbols.iter().filter(|d| used.contains(&("symbol", d.key.clone()))) {
        if d.points {
            out.push(issue!(Severity::Warning, None, "Symbol {} of the standard {} has other connection points than the shipped one it replaces: wires may no longer reach it", d.key, d.standard));
        }
        if d.function {
            out.push(issue!(Severity::Info, None, "Symbol {} of the standard {} has another function than the shipped one it replaces: the nets of its pages may differ", d.key, d.standard));
        }
        if d.connections {
            out.push(issue!(Severity::Info, None, "Symbol {} of the standard {} joins its connection points in another way than the shipped one it replaces: the nets of its pages may differ", d.key, d.standard));
        }
    }
    out
}

/// Library items the project uses (`used`) taken from a standard further down the list than
/// the first that has their kind (roadmap 3.6): an IEC plot frame or symbol in an NFPA project.
fn check_standards(prj: &Project, used: &std::collections::BTreeSet<(&'static str, String)>) -> Vec<Issue> {
    use openecraft_core::issue;
    prj.lower_standard_items(used)
        .into_iter()
        .map(|l| match l.kind {
            "symbol" => issue!(Severity::Warning, None, "Symbol {} is drawn as in standard {}, which comes after {} in the list of symbols or is not in it", l.key, l.standard, l.first),
            "title_block" => issue!(Severity::Warning, None, "Title block {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "report_form" => issue!(Severity::Warning, None, "The form of the report {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "report_scheme" => issue!(Severity::Warning, None, "Report scheme {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "report_definition" => issue!(Severity::Warning, None, "Report definition {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "table" => issue!(Severity::Warning, None, "Replacement table {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "labeling_scheme" => issue!(Severity::Warning, None, "Labeling scheme {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "numbering_scheme" => issue!(Severity::Warning, None, "The numbering scheme of the kind {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "property_scheme" => issue!(Severity::Warning, None, "Property arrangement {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "check_scheme" => issue!(Severity::Warning, None, "Check scheme {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "component_class" => issue!(Severity::Warning, None, "Macro {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "revision_style" => issue!(Severity::Warning, None, "Revision style {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "comparison_scheme" => issue!(Severity::Warning, None, "Comparison scheme {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "import_scheme" => issue!(Severity::Warning, None, "Import scheme {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            "revision_index_scheme" => issue!(Severity::Warning, None, "The numbering scheme of the revision index {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
            _ => issue!(Severity::Warning, None, "Plot frame {} comes from standard {}, further down the list than {}", l.key, l.standard, l.first),
        })
        .collect()
}

/// Problems of the 3D routing and frozen routes whose length changed.
fn check_routing(routing: &openecraft_core::routing3d::Routing) -> Vec<Issue> {
    let mut v: Vec<Issue> = routing
        .problems
        .iter()
        .map(|p| {
            let severity = match p.level {
                openecraft_core::routing3d::Level::Error => Severity::Error,
                openecraft_core::routing3d::Level::Warning => Severity::Warning,
                openecraft_core::routing3d::Level::Info => Severity::Info,
            };
            Issue::plain(severity, p.message.clone(), p.target)
        })
        .collect();
    if !routing.changes.is_empty() {
        v.push(openecraft_core::issue!(Severity::Info, None, "{} frozen routes changed their length", routing.changes.len()));
    }
    v
}

/// Part numbers of the project that differ only in case, in the order of the parts, and of two of them the one no
/// device, item or other part has.
fn part_numbers_alike(prj: &Project) -> Vec<(Vec<String>, Option<String>)> {
    let mut groups: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for number in prj.parts.iter().map(|p| &p.number) {
        // Upper case first: `STRASSE` and `Straße` are one number where numbers are compared in upper case.
        let group = groups.entry(number.to_uppercase().to_lowercase()).or_default();
        if !group.contains(&number.as_str()) {
            group.push(number);
        }
    }
    let mut groups: Vec<Vec<&str>> = groups.into_values().filter(|g| g.len() > 1).collect();
    if groups.is_empty() {
        return Vec::new();
    }
    groups.sort_by_key(|g| prj.parts.iter().position(|p| p.number == g[0]));
    let mut named: BTreeSet<&str> = prj.devices.iter().flat_map(|(_, d)| &d.parts).map(|r| r.number.as_str()).collect();
    named.extend(prj.layout.enclosures.iter().flat_map(|e| std::iter::once(e.part.as_str()).chain(e.items.iter().map(|i| i.part.as_str()))));
    for p in &prj.parts {
        named.extend(p.components.iter().map(|c| c.number.as_str()).chain(p.required_accessories.iter().map(String::as_str)).chain([p.successor.as_str(), p.variant_of.as_str()]));
    }
    let spare = |g: &[&str]| match (named.contains(g[0]), named.contains(g[1])) {
        (true, false) if g.len() == 2 => Some(g[1].to_string()),
        (false, true) if g.len() == 2 => Some(g[0].to_string()),
        _ => None,
    };
    groups.into_iter().map(|g| (g.iter().map(|n| n.to_string()).collect(), spare(&g))).collect()
}

/// One issue per group of [`part_numbers_alike`]. The files of the parts are kept apart (`storage::part_file`), but a
/// search or a system that ignores case takes them for one part.
fn check_part_number_case(groups: &[(Vec<String>, Option<String>)]) -> Vec<Issue> {
    let issue = |(numbers, spare): &(Vec<String>, Option<String>)| {
        let found = openecraft_core::issue!(Severity::Warning, None, "The part numbers {} differ only in case", numbers.join(", ")).of_parts(numbers.iter().cloned());
        match spare {
            Some(n) => found.fixed_by(quick_fix(tr_const!("Delete the part {} from the project, which nothing uses"), &[n], "delete_project_part", json!({ "part": n }))),
            None => found,
        }
    };
    groups.iter().map(issue).collect()
}

/// The foreign keys whose object is gone, as (system, foreign ID, object); nothing is
/// looked at when the project has no keys.
fn foreign_keys_without_object(prj: &Project) -> Vec<(String, String, u64)> {
    if prj.foreign_keys.is_empty() {
        return Vec::new();
    }
    let ids: std::collections::HashSet<u64> = prj.object_ids().into_iter().collect();
    prj.foreign_keys.iter().filter(|k| !ids.contains(&k.object)).map(|k| (k.system.to_string(), k.foreign.to_string(), k.object)).collect()
}

fn check_configurations(found: &[openecraft_core::config::instances::Behind]) -> Vec<Issue> {
    let mut v = Vec::new();
    for b in found {
        if b.is_outdated() {
            v.push(openecraft_core::issue!(Severity::Warning, None, "Configuration {}: its pages are outdated (missing: {}, to change: {}, without a component: {})", b.name, b.missing, b.outdated, b.gone));
        }
        v.extend(b.errors.iter().map(|(path, e)| match path.as_str() {
            "" => openecraft_core::issue!(Severity::Error, None, "Configuration {} fails: {}", b.name, e),
            path => openecraft_core::issue!(Severity::Error, None, "Configuration {}: component {} fails: {}", b.name, path, e),
        }));
    }
    v
}

fn check_record_references(fields: &[(String, u64, String)]) -> Vec<Issue> {
    fields.iter().map(|(kind, id, field)| openecraft_core::issue!(Severity::Warning, None, "Record {} ({}): the object of the field {} does not exist", id, kind, field)).collect()
}

/// The fields of records of plugins that name an object the project does not have: kind, record, field.
fn records_without_object(prj: &Project) -> Vec<(String, u64, String)> {
    use openecraft_core::model::records::FieldKind;
    if prj.records.is_empty() {
        return Vec::new();
    }
    let ids: std::collections::HashSet<u64> = prj.object_ids().into_iter().collect();
    let mut found = Vec::new();
    for (id, record) in &prj.records {
        let Some(kind) = prj.record_kinds.get(&record.kind) else { continue };
        for (name, value) in &record.fields {
            let object = value.as_u64().filter(|o| *o != 0 && kind.fields.get(name).is_some_and(|f| f.kind == FieldKind::Object));
            if object.is_some_and(|o| !ids.contains(&o)) {
                let title = if kind.title.is_empty() { &record.kind } else { &kind.title };
                found.push((title.clone(), *id, name.clone()));
            }
        }
    }
    found
}

/// A key without its object is kept, so that the next import from the system knows the
/// object was deleted here; the check says so.
fn check_foreign_keys(keys: &[(String, String, u64)]) -> Vec<Issue> {
    keys.iter().map(|(system, foreign, _)| openecraft_core::issue!(Severity::Info, None, "The object with the ID {} of {} was deleted; remove the foreign key when the other system should forget it", foreign, system)).collect()
}

/// Project texts without a translation into a target language: the counts of `translation::missing_counts` are all the
/// check reads, so that an edit that changes none of them leaves its issues.
fn check_translations(counts: &[(String, usize)]) -> Vec<Issue> {
    counts
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(lang, n)| openecraft_core::issue!(Severity::Info, None, "{} texts are not translated into {}", n, openecraft_core::translation::language_name(lang)))
        .collect()
}

/// The open connection points of the netlist `nl`. A terminal that a jumper joins to others is fed
/// by it, so its free clamps are listed only with `on_jumpers` (check `jumpered_open_points`,
/// off by default) and the other open points only without (roadmap 2.21).
fn open_points(prj: &Project, nl: &Netlist, on_jumpers: bool) -> Vec<Issue> {
    let mut v = Vec::new();
    let mut unconnected: Vec<_> = nl.unconnected.clone();
    unconnected.sort();
    let jumpered = openecraft_core::strips::jumpered_terminals(prj);
    for &(pi, sid, pin) in &unconnected {
        if let Some((si, s)) = prj.pages[pi].symbols.iter().enumerate().find(|(_, s)| s.id == sid) {
            if openecraft_core::fluid::vents(prj, PinRef { page: pi, sym: si, pin }) {
                continue; // reported by the fluid check
            }
            let terminal = prj.symbol(&s.sym).filter(|d| s.func(d) == Func::Terminal && pin < d.pins.len());
            if (terminal.is_some() && jumpered.contains(&(pi, si))) != on_jumpers {
                continue;
            }
            // A free clamp beside a wired one on the same side of a terminal is no open end.
            if let Some(def) = terminal {
                if def.side_pins(def.pins[pin].pos.y > 0.0).iter().any(|&o| !unconnected.contains(&(pi, sid, o))) {
                    continue;
                }
            }
            let d = pin_designation(prj, PinRef { page: pi, sym: si, pin });
            v.push(openecraft_core::issue!(Severity::Warning, Some((pi, sid)), "Open connection point {} ({})", d, loc_str(prj, pi, s.pos)).discriminated(pin.to_string()));
        }
    }
    v
}

/// Project check ("Prüfläufe"): finds typical engineering mistakes.
pub fn check(prj: &Project, idx: &Index, nl: &Netlist) -> Vec<Issue> {
    let mut v = check_function_parts(prj);
    let placed = openecraft_core::parts::placed_kinds(prj);
    for tag in idx.sorted_tags() {
        let dev = &idx.devices[tag];
        let t = |l: &openecraft_core::index::Loc| Some((l.page, l.sym_id));
        if dev.mains.is_empty() && !dev.auxs.is_empty() {
            v.push(openecraft_core::issue!(Severity::Error, t(&dev.auxs[0]), "{}: auxiliary function(s) without main function", tag).discriminated(""));
        }
        let mains = mains_of_main_parts(prj, tag, &dev.mains);
        if mains.len() > 1 && !poles_of_one_device(prj, tag, &mains) {
            let found = openecraft_core::issue!(Severity::Error, t(&mains[1]), "{}: main function placed {} times", tag, mains.len()).discriminated(mains.len().to_string());
            let fix = if mains.len() == 2 { link_fix(prj, (mains[0].page, mains[0].sym_id), (mains[1].page, mains[1].sym_id)) } else { None };
            v.push(match fix { Some(fix) => found.fixed_by(fix), None => found });
        }
        v.extend(shared_points(prj, tag, &dev.mains, &dev.auxs));
        if let Some(l) = dev.boxes.first().filter(|_| dev.mains.is_empty()) {
            v.push(openecraft_core::issue!(Severity::Warning, t(l), "{}: device box extends or shows a device that is not placed", tag).discriminated(""));
        }
        if !dev.others.is_empty() {
            // Duplicate terminal numbers / PLC addresses / device connection points (plug
            // pins: see `plugs::problems`)
            let mut seen: HashMap<String, usize> = HashMap::new();
            let function_pins: Vec<&String> = dev.mains.iter().chain(&dev.auxs)
                .filter_map(|l| prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id))
                .flat_map(|s| s.pins.iter()).filter(|d| !d.is_empty()).collect();
            let mut pins: Option<Vec<String>> = None;
            for l in &dev.others {
                let s = prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id);
                let func = s.and_then(|s| prj.symbol(&s.sym).map(|d| s.func(&d)));
                if let Some(s) = s.filter(|_| !matches!(func, Some(Func::Plug(_)))) {
                    // Terminals by their key: the levels of one block are terminals of their own.
                    let designation = match func {
                        Some(Func::Connection) => s.pins.first().cloned().unwrap_or_default(),
                        Some(Func::Terminal) => prj.terminal_key(s),
                        _ => s.label.clone(),
                    };
                    if openecraft_core::device_boxes::is_view_point(prj, &prj.pages[l.page], s) {
                        if !pins.get_or_insert_with(|| openecraft_core::device_boxes::device_pins(prj, tag)).contains(&designation) {
                            v.push(openecraft_core::issue!(Severity::Warning, t(l), "{}: device box shows connection point '{}' that the device does not have", tag, designation).discriminated(designation.clone()));
                        }
                        continue;
                    }
                    let c = seen.entry(designation.clone()).or_default();
                    *c += 1 + usize::from(*c == 0 && func == Some(Func::Connection) && function_pins.contains(&&designation));
                    if *c == 2 {
                        v.push(openecraft_core::issue!(Severity::Warning, t(l), "{}: designation '{}' used more than once", tag, designation).discriminated(designation.clone()));
                    }
                }
            }
        }
        let data = prj.devices.get(tag);
        for r in data.map(|d| d.parts.as_slice()).unwrap_or(&[]) {
            if !prj.parts.iter().any(|p| p.number == r.number) && !prj.placeholder(&r.number) {
                let l = dev.mains.first().or(dev.others.first()).or(dev.auxs.first());
                v.push(openecraft_core::issue!(Severity::Error, l.and_then(t), "{}: part {} is not in the project parts (Parts management › synchronize)", tag, r.number).discriminated(r.number.clone()));
            }
        }
        // Function templates: more functions placed than the parts provide? Not known
        // yet while a part number is a template placeholder.
        let pending = data.is_some_and(|d| d.parts.iter().any(|r| prj.placeholder(&r.number)));
        let usage = openecraft_core::parts::usage_of(prj, None, tag, placed.get(tag.as_str()).map(Vec::as_slice).unwrap_or(&[]));
        let has_templates = usage.values().any(|(_, avail)| *avail > 0);
        if has_templates && !pending {
            for (kind, (placed, avail)) in &usage {
                if !matches!(kind, openecraft_core::parts::FnKind::Terminal | openecraft_core::parts::FnKind::PlugPin) && placed > avail {
                    let l = dev.mains.first().or(dev.auxs.first()).or(dev.others.first());
                    v.push(openecraft_core::issue!(Severity::Warning, l.and_then(t), "{}: {}× {} placed, assigned parts provide {}", tag, placed, tr(kind.title()), avail).discriminated(format!("{}|{placed}|{avail}", kind.title())));
                }
            }
        }
        let has_part = data.map(|d| !d.parts.is_empty()).unwrap_or(false);
        if !has_part && (!dev.mains.is_empty() || !dev.others.is_empty()) {
            let l = dev.mains.first().or(dev.others.first()).unwrap();
            v.push(openecraft_core::issue!(Severity::Info, t(l), "{}: no part assigned", tag).discriminated(""));
        }
    }
    for (name, locs) in idx.interruptions.iter() {
        let label = &prj.pages[locs[0].page].symbols.iter().find(|s| s.id == locs[0].sym_id).unwrap().label;
        if locs.len() == 1 {
            v.push(openecraft_core::issue!(Severity::Warning, Some((locs[0].page, locs[0].sym_id)), "Interruption point '{}' has no counterpart", label).discriminated(""));
        } else if let Some(sources) = idx.star_sources.get(name) {
            // Sources alone refer to nothing.
            for l in sources.iter().filter(|_| sources.len() == locs.len()) {
                v.push(openecraft_core::issue!(Severity::Warning, Some((l.page, l.sym_id)), "Interruption point '{}' has no counterpart", label).discriminated(""));
            }
        } else if prj.xref.interruptions == InterruptionMode::Pairs {
            // In pairs the last point of an odd number has no partner.
            if let Some(l) = locs.iter().find(|l| idx.interruption_targets(prj, name, l.sym_id).is_empty()) {
                v.push(openecraft_core::issue!(Severity::Warning, Some((l.page, l.sym_id)), "Interruption point '{}' has no counterpart", label).discriminated(""));
            }
        } else if prj.xref.interruptions == InterruptionMode::Chain {
            // A point that goes on from the last page, or comes in on the first; one set to that is a finding of `interruption_directions`.
            let set = |l: &openecraft_core::index::Loc| prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id).is_some_and(|s| openecraft_core::references::chain_direction(prj, s).is_some());
            // The points between always have a page before and after them: a potential runs over every page.
            let pages = openecraft_core::index::chain_pages(&idx.interruption_points(prj, name));
            let (first, last) = (pages[0], pages[pages.len() - 1]);
            for l in locs.iter().filter(|l| (l.page == first || l.page == last) && !set(l) && idx.interruption_targets(prj, name, l.sym_id).is_empty()) {
                v.push(openecraft_core::issue!(Severity::Warning, Some((l.page, l.sym_id)), "Interruption point '{}' has no counterpart", label).discriminated(""));
            }
        }
    }
    for (pi, pg) in prj.pages.iter().enumerate() {
        let (w, h) = openecraft_core::frame::of_page(prj, pi).size();
        for s in &pg.symbols {
            let Some(def) = prj.symbol(&s.sym) else {
                v.push(openecraft_core::issue!(Severity::Error, Some((pi, s.id)), "Unknown symbol '{}'", s.sym));
                continue;
            };
            // A shield point without a cable is a finding of `cable_cores`.
            if def.func.has_tag() && s.tag.trim().is_empty() && !s.is_shield_point() {
                v.push(openecraft_core::issue!(Severity::Error, Some((pi, s.id)), "{} without device tag on page {}", def.name, pg.name).discriminated(def.name.to_string()));
            }
            if !(0.0..=w).contains(&s.pos.x) || !(0.0..=h).contains(&s.pos.y) {
                let name = if s.tag.is_empty() { def.name.to_string() } else { s.tag.clone() };
                v.push(openecraft_core::issue!(Severity::Warning, Some((pi, s.id)), "{} lies outside page {}", name, pg.name).discriminated(""));
            }
        }
    }
    v.extend(open_points(prj, nl, false));
    for net in &nl.nets {
        let target = || net.pins.first().map(|p| (p.page, prj.pages[p.page].symbols[p.sym].id));
        if let Some(potentials) = openecraft_core::potentials::short_name(prj, net) {
            v.push(openecraft_core::issue!(Severity::Error, target(), "Short circuit between potentials {}", potentials));
        } else if let Some((a, b)) = openecraft_core::potentials::doubtful_between(prj, net) {
            v.push(openecraft_core::issue!(Severity::Warning, target(), "The potentials {} and {} are joined: check that this is intended", a, b));
        } else if let Some((minus, pe)) = openecraft_core::potentials::grounded_minus(prj, net) {
            v.push(openecraft_core::issue!(Severity::Info, target(), "{} is joined with {}: the supply is grounded", minus, pe));
        }
    }
    v.sort_by_key(|i| i.severity);
    v
}

fn check_function_parts(prj: &Project) -> Vec<Issue> {
    let mut issues = Vec::new();
    for (pi, page) in prj.pages.iter().enumerate() {
        for s in page.symbols.iter().filter(|s| !s.is_placement()) {
            if let Some(number) = s.values.get("function.part_number") {
                if s.selected_part_number(prj).is_none() {
                    issues.push(openecraft_core::issue!(Severity::Error, Some((pi, s.id)), "{}: selected part {} is no longer assigned to this device", s.tag, number).discriminated(number.clone()));
                }
            }
        }
    }
    issues
}

fn check_bill_numbers(prj: &Project, idx: &Index, an: &dyn openecraft_core::harness::Wired, ends: &openecraft_core::production::Ends) -> Vec<Issue> {
    crate::bill::numbers::problems(prj, crate::reports::bom_groups(prj, idx, an, ends).keys())
}

fn check_open_tags(prj: &Project) -> Vec<Issue> {
    let name = |id: u64| openecraft_core::properties::find_symbol(prj, id).and_then(|(_, s)| prj.symbol(&s.sym)).map(|d| tr(d.name)).unwrap_or_default();
    let untagged = openecraft_core::numbering::untagged(prj).into_iter().map(|at| openecraft_core::issue!(Severity::Warning, Some(at), "{} has no device tag", name(at.1)));
    openecraft_core::numbering::open_tags(prj).into_iter().map(|(tag, at)| openecraft_core::issue!(Severity::Warning, at, "{} is still to be numbered", tag)).chain(untagged).collect()
}

/// Accessories (auxiliary and signal contacts, …) only work attached to a part they
/// fit: one on a device without such a part is a mistake.
fn check_accessories(prj: &Project, idx: &Index) -> Vec<Issue> {
    openecraft_core::parts::loose_accessories(prj)
        .into_iter()
        .filter(|(tag, _)| !prj.devices.get(tag).is_some_and(|d| d.parts.iter().any(|r| prj.placeholder(&r.number))))
        .map(|(tag, number)| {
            let target = idx.devices.get(&tag).and_then(|d| d.mains.first().or(d.auxs.first()).or(d.others.first())).map(|l| (l.page, l.sym_id));
            openecraft_core::issue!(Severity::Warning, target, "{}: accessory {} fits none of the device's parts", tag, number).discriminated(number.clone())
        })
        .collect()
}

/// A part of a device without an accessory it does not work without (roadmap 2.22, decision 9).
fn check_required_accessories(prj: &Project, idx: &Index) -> Vec<Issue> {
    // Most projects have no part that requires an accessory: their devices are not walked.
    if !prj.parts.iter().chain(openecraft_core::parts::catalog()).any(|p| !p.required_accessories.is_empty()) {
        return Vec::new();
    }
    let mut issues = Vec::new();
    for (tag, data) in &prj.devices {
        for openecraft_core::parts::MissingAccessory { of, number, choose, .. } in openecraft_core::parts::missing_required_accessories(prj, None, tag) {
            let part = data.parts.iter().find(|r| r.id == of).map_or("", |r| r.number.as_str());
            let target = idx.devices.get(tag.as_str()).and_then(|d| d.mains.first().or(d.auxs.first()).or(d.others.first())).map(|l| (l.page, l.sym_id));
            let issue = match openecraft_core::parts::project_part(prj, &number).filter(|_| choose) {
                Some(list) => openecraft_core::issue!(Severity::Warning, target, "{}: part {} lacks an accessory of the list {}", tag, part, list.description),
                None => openecraft_core::issue!(Severity::Warning, target, "{}: part {} lacks its required accessory {}", tag, part, number)
                    .fixed_by(quick_fix(tr_const!("Add the required accessories to {}"), &[tag], "add_accessories", json!({ "tag": tag }))),
            };
            issues.push(issue.discriminated(format!("{part} {number}")));
        }
    }
    issues
}

/// Devices whose main function is placed in none of the representations that can hold it (roadmap 2.16): a panel item, in
/// 2D and in 3D, and an overview only show it. A device with contacts alone or a device box is left to the check
/// `devices`; one drawn with terminals, plug pins or PLC points has no main function by nature.
fn check_main_functions(prj: &Project, idx: &Index) -> Vec<Issue> {
    use openecraft_core::placements::{draws_main, may_be_main};
    let symbol = |l: &openecraft_core::index::Loc| prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id);
    let open = |tag: &str| {
        idx.devices.get(tag).is_none_or(|d| {
            [&d.mains, &d.auxs, &d.others, &d.boxes].iter().all(|l| l.is_empty()) && !d.overviews.iter().any(|l| symbol(l).is_some_and(|s| !s.is_placement() && may_be_main(prj, l.page, s)))
        })
    };
    // The open devices with the numbers of their parts.
    let mut devices: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (tag, data) in prj.devices.iter().filter(|(tag, _)| open(tag)) {
        devices.entry(tag).or_default().extend(data.parts.iter().map(|r| r.number.as_str()));
    }
    let whole = |it: &&panel::PanelItem| it.kind == panel::ItemKind::Device && !it.tag.is_empty() && it.terminal.is_empty() && !it.single_part;
    for it in prj.layout.enclosures.iter().flat_map(|e| &e.items).filter(whole).filter(|it| open(&it.tag)) {
        devices.entry(it.tag.as_str()).or_default().insert(it.part.as_str());
    }
    // Main functions drawn on overview pages, which the evaluation does not read: the first of each device.
    let mut shown: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, pg)| pg.kind == PageKind::Overview && !prj.analysed(pg)) {
        for s in pg.symbols.iter().filter(|s| !s.tag.is_empty() && draws_main(prj, s) && open(&s.tag)) {
            shown.entry(&s.tag).or_insert((pi, s.id));
            devices.entry(&s.tag).or_default();
        }
    }
    if devices.is_empty() {
        return Vec::new();
    }
    // What has no main function.
    let mut without: BTreeSet<&str> = prj.strips.keys().chain(prj.plugs.keys()).chain(prj.plc_cards.keys()).map(String::as_str).collect();
    without.extend(prj.cables.iter().map(|c| c.tag.as_str()));
    without.extend(prj.fluid.groups.iter().map(|g| g.tag.as_str()));
    without.extend(prj.layout.enclosures.iter().map(|e| e.device_tag.as_str()));
    let mut known: HashMap<&str, bool> = HashMap::new();
    let mut found: Vec<(&str, Option<(usize, u64)>)> = Vec::new();
    let material = |tag: &str| prj.devices.get(tag).is_some_and(|d| openecraft_core::parts::is_material_device(prj, tag, d));
    for (tag, parts) in devices.into_iter().filter(|(tag, _)| !without.contains(tag) && !material(tag)) {
        let drawn = shown.get(tag).copied();
        if drawn.is_some() || parts.into_iter().any(|n| *known.entry(n).or_insert_with(|| has_main_function(prj, n))) {
            let overview = || idx.devices.get(tag).and_then(|d| d.overviews.first()).map(|l| (l.page, l.sym_id));
            found.push((tag, drawn.or_else(overview)));
        }
    }
    found.sort_by(|a, b| natural_cmp(a.0, b.0));
    found
        .into_iter()
        .map(|(tag, target)| {
            let issue = openecraft_core::issue!(Severity::Info, target, "{}: main function not placed", tag);
            match prj.device_id(tag) {
                Some(id) => issue.about([id]).discriminated(""),
                None => issue,
            }
        })
        .collect()
}

/// Whether the part `number` has a function template drawn with the symbol of a main function. An accessory (an auxiliary
/// contact block, a release) belongs to the main part of its device.
fn has_main_function(prj: &Project, number: &str) -> bool {
    let main = |kind| openecraft_core::unplaced::symbol_for(kind).and_then(|key| prj.symbol(key)).is_some_and(|d| matches!(d.func, Func::Main { .. }));
    openecraft_core::parts::find_part(prj, None, number).is_some_and(|p| !p.accessory && p.functions.iter().any(|f| main(f.kind)))
}

/// The component numbers of part `p` of the project, a variant's taken from its bases when it
/// has none of its own (roadmap 2.22).
fn assembly_components(prj: &Project, p: &openecraft_core::parts::Part) -> Vec<String> {
    let part = openecraft_core::parts::variant::resolve(p, &|n| openecraft_core::parts::stored_part(prj, None, n));
    part.components.iter().map(|c| c.number.clone()).collect()
}

/// A part of the project that contains itself through its assemblies (roadmap 2.22 PR 4): each
/// part on the way round is reported. `parts` holds the number and component numbers of each
/// part of the project; the built-in catalog gives the others.
fn check_assembly_cycles(parts: &[(String, Vec<String>)]) -> Vec<Issue> {
    let components = |number: &str| match parts.iter().find(|(n, _)| n == number) {
        Some((_, c)) => c.clone(),
        None => openecraft_core::parts::catalog().iter().find(|p| p.number == number).map(|p| p.components.iter().map(|c| c.number.clone()).collect()).unwrap_or_default(),
    };
    parts
        .iter()
        .filter_map(|(number, _)| {
            let mut way = openecraft_core::parts::assembly_cycle(number, &components)?;
            way.push(number.clone());
            Some(openecraft_core::issue!(Severity::Warning, None, "Part {} contains itself: {}", number, way.join(" > ")).discriminated(number.clone()).of_parts([number.clone()]))
        })
        .collect()
}

/// A part variant whose chain of bases comes back to it (roadmap 2.22 PR 5): each part on the
/// way round is reported. `parts` holds the number and base of each part of the project; the
/// built-in catalog gives the others.
fn check_variant_cycles(parts: &[(String, String)]) -> Vec<Issue> {
    use openecraft_core::parts::{catalog, variant, Part};
    let own: Vec<Part> = parts.iter().map(|(number, variant_of)| Part { number: number.clone(), variant_of: variant_of.clone(), ..Default::default() }).collect();
    let find = |n: &str| own.iter().find(|p| p.number == n).or_else(|| catalog().iter().find(|p| p.number == n));
    own.iter()
        .filter(|p| !p.variant_of.is_empty())
        .filter_map(|p| {
            let mut way = variant::cycle(&p.number, &find)?;
            way.push(p.number.clone());
            Some(openecraft_core::issue!(Severity::Warning, None, "Part {} is a variant of itself: {}", p.number, way.join(" > ")).discriminated(p.number.clone()).of_parts([p.number.clone()]))
        })
        .collect()
}

/// A function of a device: page, symbol id and whether it is a main function.
type FunctionAt = (usize, u64, bool);

/// Connection point designations of a device that two or more of its functions drawn the same way
/// (multi-line, single-line, …) use (EPLAN E-15-040): one message per set of functions, at the last of
/// them. Functions that are all main functions are left to "main function placed {} times".
fn shared_points(prj: &Project, tag: &str, mains: &[openecraft_core::index::Loc], auxs: &[openecraft_core::index::Loc]) -> Vec<Issue> {
    let mut users: BTreeMap<(&str, &str), Vec<FunctionAt>> = BTreeMap::new();
    // The designations in the order of the symbol that has them first.
    let mut order: HashMap<&str, usize> = HashMap::new();
    for (l, main) in mains.iter().map(|l| (l, true)).chain(auxs.iter().map(|l| (l, false))) {
        let Some(s) = prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id) else { continue };
        let ty = openecraft_core::representation::symbol_type(prj, l.page, &s.sym).key;
        for (k, pin) in s.pins.iter().enumerate().filter(|(_, p)| !p.is_empty()) {
            order.entry(pin.as_str()).or_insert(k);
            let at = users.entry((ty, pin.as_str())).or_default();
            if !at.iter().any(|(_, id, _)| *id == s.id) {
                at.push((l.page, s.id, main));
            }
        }
    }
    let mut sets: BTreeMap<Vec<FunctionAt>, Vec<&str>> = BTreeMap::new();
    for ((_, pin), mut at) in users.into_iter().filter(|(_, at)| at.len() > 1) {
        at.sort();
        sets.entry(at).or_default().push(pin);
    }
    sets.into_iter()
        .filter(|(at, _)| !at.iter().all(|(.., main)| *main))
        .map(|(at, mut pins)| {
            pins.sort_by_key(|p| order.get(p).copied().unwrap_or(usize::MAX));
            let (page, id, _) = at[at.len() - 1];
            let mut pages: Vec<&str> = at.iter().map(|(p, ..)| prj.pages[*p].name.as_str()).collect();
            pages.dedup();
            let pins = pins.join("/");
            let found = openecraft_core::issue!(Severity::Error, Some((page, id)), "{}: connection points {} used by {} functions (pages {})", tag, pins, at.len(), pages.join(", "))
                .about(at.iter().map(|(_, o, _)| *o).filter(|o| *o != id).collect::<Vec<_>>())
                .discriminated(pins);
            let fix = if at.len() == 2 { link_fix(prj, (at[0].0, at[0].1), (at[1].0, at[1].1)) } else { None };
            match fix { Some(fix) => found.fixed_by(fix), None => found }
        })
        .collect()
}

/// The quick fix of a function drawn twice, `first` and `second` (page, id): the second drawing becomes a further
/// placement of the first (`link_placement`), drawn in multi-line its pair cross-reference; the first when only that
/// way round `link_placement` takes it (the second is wired). None when it takes neither, as for two kinds of contact
/// with the same connection points or two wired drawings.
fn link_fix(prj: &Project, first: (usize, u64), second: (usize, u64)) -> Option<openecraft_core::issue::Fix> {
    use openecraft_core::placements::{can_be_pair, can_link};
    let symbol = |(page, id): (usize, u64)| prj.pages[page].symbols.iter().find(|s| s.id == id);
    let (a, b) = (symbol(first)?, symbol(second)?);
    let pair = can_be_pair(prj, second.0, b, first.0, a);
    let ((page, id), (at, function)) = [(second, first), (first, second)].into_iter().find(|((_, id), (_, f))| can_link(prj, *id, *f))?;
    let text = if pair { tr_const!("Make the drawing on page {} a pair cross-reference of the function on page {}") } else { tr_const!("Make the drawing on page {} a further placement of the function on page {}") };
    Some(quick_fix(text, &[&prj.pages[page].name, &prj.pages[at].name], "link_placement", json!({ "id": id, "function": function })))
}

/// Several main functions of one device are its poles or channels drawn one by one
/// (a fuse holder per pole, a surge arrester per conductor, the fuses of a fuse
/// block): all of one kind, which its parts provide as often as they are placed.
/// The main functions of a device without those its accessories provide: the
/// undervoltage release and the motor operator of a circuit breaker are coils drawn
/// on their own, not a second circuit breaker.
fn mains_of_main_parts(prj: &Project, tag: &str, mains: &[openecraft_core::index::Loc]) -> Vec<openecraft_core::index::Loc> {
    let mut spare: HashMap<openecraft_core::parts::FnKind, usize> = HashMap::new();
    let refs = prj.devices.get(tag).map(|d| d.parts.as_slice()).unwrap_or_default();
    for r in refs {
        let Some(p) = openecraft_core::sizing::part(prj, &r.number).filter(|p| p.accessory) else { continue };
        for f in &p.functions {
            *spare.entry(f.kind).or_default() += r.quantity() as usize;
        }
    }
    let kind = |l: &openecraft_core::index::Loc| prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id).and_then(|s| openecraft_core::functions::kind_of(prj, s));
    mains
        .iter()
        .filter(|l| match kind(l).and_then(|k| spare.get_mut(&k)).filter(|n| **n > 0) {
            Some(n) => {
                *n -= 1;
                false
            }
            None => true,
        })
        .cloned()
        .collect()
}

fn poles_of_one_device(prj: &Project, tag: &str, mains: &[openecraft_core::index::Loc]) -> bool {
    let kind = |l: &openecraft_core::index::Loc| prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id).and_then(|s| openecraft_core::functions::kind_of(prj, s));
    let Some(first) = mains.first().and_then(kind) else { return false };
    let provided = openecraft_core::parts::available_functions(prj, None, tag).iter().filter(|f| f.kind == first).count();
    mains.iter().all(|l| kind(l) == Some(first)) && provided >= mains.len()
}

/// Panel layout checks: enclosures of mounting pages and unplaced devices; the
/// checks of the layout itself are the built-in plugin `panel_checks` (openecraft-api).
fn check_layout(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        // A mounting layout or model view page can show further enclosures in its views.
        let views = pg
            .mounting_views
            .iter()
            .filter(|_| matches!(pg.kind, PageKind::Mounting(_)))
            .filter_map(|x| x.enclosure)
            .chain(pg.model.placed.iter().filter(|_| matches!(pg.kind, PageKind::Model(_))).filter_map(|x| x.enclosure));
        let shown: BTreeSet<u64> = pg.kind.enclosure().into_iter().chain(views).collect();
        for id in shown {
            if !prj.layout.enclosures.iter().any(|e| e.id == id) {
                v.push(openecraft_core::issue!(Severity::Warning, Some((pi, 0)), "Page {}: its enclosure no longer exists", pg.name).about([pg.id]).discriminated(id.to_string()));
            }
        }
    }
    if prj.layout.enclosures.is_empty() {
        return v;
    }
    for d in panel::devices_to_place(prj) {
        let target = prj.pages.iter().enumerate().find_map(|(pi, pg)| pg.symbols.iter().find(|s| s.tag == d.tag).map(|s| (pi, s.id)));
        v.push(openecraft_core::issue!(Severity::Info, target, "{}: not placed in the panel layout", d.tag).discriminated(""));
    }
    v
}

/// Wires that end in empty space (not on a connection point or another wire). Ends
/// near the left or right edge of the drawing area are rails continued on the next
/// page and stay unreported.
fn check_open_wire_ends(prj: &Project, open: &Netlist) -> Vec<Issue> {
    const EDGE: f32 = 12.0;
    let mut v = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, pg)| prj.analysed(pg)) {
        let area = openecraft_core::frame::of_page(prj, pi).area();
        let at_edge = |x: f32| x - area.min.x <= EDGE || area.max.x - x <= EDGE;
        for (id, q) in openecraft_core::netlist::open_wire_ends(prj, pg).into_iter().filter(|(_, q)| !at_edge(q.x)) {
            let found = openecraft_core::issue!(Severity::Warning, Some((pi, id)), "Wire ends open at {}", loc_str(prj, pi, q)).discriminated(wire_end(pg, id, q));
            let fix = loose_line(prj, pi, open, id).zip(openecraft_core::structure::name_of_page(prj, pi)).map(|(ids, page)| {
                quick_fix(tr_const!("Delete the line, which reaches no connection point"), &[], "delete_items", json!({ "page": page, "ids": ids }))
            });
            v.push(match fix { Some(fix) => found.fixed_by(fix), None => found });
        }
    }
    v
}

/// The wires joined to wire `id` of page `pi` with the connection symbols on them, when they reach no connection point and
/// carry no data of the user (a cable, a connection definition point): what nothing is lost by deleting.
fn loose_line(prj: &Project, pi: usize, open: &Netlist, id: u64) -> Option<BTreeSet<u64>> {
    let pg = &prj.pages[pi];
    if !prj.page_editable(pg) {
        return None;
    }
    let net = open.net_of_wire(id).filter(|n| n.pins.is_empty() && n.view_pins.is_empty() && n.wires.iter().all(|w| w.0 == pi))?;
    let mut ids: BTreeSet<u64> = net.wires.iter().map(|w| w.1).collect();
    let wires: Vec<&Wire> = pg.wires.iter().filter(|w| ids.contains(&w.id)).collect();
    let defined = |c: &ConnDef| !c.hidden && openecraft_core::conndef::wire_of(pg, c).is_some_and(|w| ids.contains(&w.id));
    if wires.iter().any(|w| !w.cable.is_empty()) || pg.conn_defs.iter().any(defined) {
        return None;
    }
    ids.extend(pg.junctions.iter().filter(|j| wires.iter().any(|w| openecraft_core::netlist::junctions::touches(w, j.pos))).map(|j| j.id));
    Some(ids)
}

/// Which end of wire `id` lies at `q` (`a` or `b`): what tells the open ends of a wire apart in the key of a finding,
/// unlike their place or their order, which change when the wire moves or its other end is connected.
fn wire_end(pg: &Page, id: u64, q: openecraft_core::geom::P) -> &'static str {
    if pg.wires.iter().find(|w| w.id == id).is_some_and(|w| !w.a.same(q) && w.b.same(q)) { "b" } else { "a" }
}

/// The block properties whose format is estimated to take more steps than
/// [`openecraft_core::block_format::EXPENSIVE_STEPS`] (the budget of a format is five times that).
/// Reads the definitions only; PR 5 adds the set counts of the project to the declared reads.
fn check_expensive_formats(db: &openecraft_core::properties::Library) -> Vec<Issue> {
    let limit = openecraft_core::block_format::EXPENSIVE_STEPS;
    openecraft_core::block_format::expensive_in(db)
        .into_iter()
        .map(|(key, steps)| openecraft_core::issue!(Severity::Warning, None, "The format of {} takes about {} steps, more than {}", key, steps, limit))
        .collect()
}

/// One warning per property and level with values its definition no longer allows, each with the quick fix that
/// removes them all ([`openecraft_core::properties::remove_disallowed_values`]).
fn check_disallowed_values(found: &[(String, openecraft_core::properties::OverrideLevel, usize)]) -> Vec<Issue> {
    use openecraft_core::properties::OverrideLevel;
    let fix = || quick_fix(tr_const!("Remove the property values at levels no longer allowed"), &[], "remove_disallowed_values", json!({}));
    found
        .iter()
        .map(|(key, level, n)| {
            let issue = match level {
                OverrideLevel::Project => openecraft_core::issue!(Severity::Warning, None, "{} keeps values for the project that its definition no longer allows ({} in all)", key, n),
                OverrideLevel::Function => openecraft_core::issue!(Severity::Warning, None, "{} keeps values in function definitions that its definition no longer allows ({} in all)", key, n),
                OverrideLevel::Object => openecraft_core::issue!(Severity::Warning, None, "{} keeps values on single objects that its definition no longer allows ({} in all)", key, n),
            };
            // The number changes as values come and go; the finding stays the same.
            issue.discriminated(format!("{key} {}", level.key())).fixed_by(fix())
        })
        .collect()
}

/// Lines a move of their device left open ([`openecraft_core::model::WireSettings::warn_moved`]),
/// one warning per line, until its connection point is connected again ([`openecraft_core::netlist::lines_left`]).
pub fn check_moved_lines(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, pg)| !pg.moved_lines.is_empty()) {
        for (m, point) in openecraft_core::netlist::lines_left(prj, pg) {
            v.push(match point {
                // By the point, so that the finding stays the same (also accepted) wherever the open end goes.
                Some((si, pin)) => {
                    let d = pin_designation(prj, PinRef { page: pi, sym: si, pin });
                    let at = loc_str(prj, pi, pg.symbols[si].pos);
                    openecraft_core::issue!(Severity::Warning, Some((pi, m.wire)), "Connection point {} ({}) lost its line in a move", d, at).about([m.symbol]).discriminated(m.point.to_string())
                }
                None => openecraft_core::issue!(Severity::Warning, Some((pi, m.wire)), "Line left open at {} after its device moved", loc_str(prj, pi, m.at)).discriminated(wire_end(pg, m.wire, m.at)),
            });
        }
    }
    v
}

/// Cable assignments, wire numbers and device tags. The cable and core of a wire are those its
/// connection reads from the core rows ([`openecraft_core::netlist::wire_cores`]).
pub fn check_wires(prj: &Project, nl: &Netlist, open: &Netlist, connections: &[openecraft_core::netlist::Connection]) -> Vec<Issue> {
    let mut v = Vec::new();
    let mut tags: HashMap<&str, usize> = HashMap::new();
    for c in &prj.cables {
        *tags.entry(c.tag.as_str()).or_default() += 1;
        if c.tag.trim().is_empty() {
            v.push(openecraft_core::issue!(Severity::Error, None, "Cable without tag").about([c.id]));
        }
        if (!c.length.is_finite() || c.length <= 0.0)
            && openecraft_core::parts::find_part(prj, None, &c.part).is_some_and(|p| p.quantity_unit == "m")
        {
            v.push(openecraft_core::issue!(Severity::Warning, None, "{}: cable length is missing; material quantity is unknown", c.tag).about([c.id]).discriminated(""));
        }
    }
    for (tag, n) in tags.iter().filter(|(t, n)| **n > 1 && !t.is_empty()) {
        v.push(openecraft_core::issue!(Severity::Error, None, "Cable {} defined {} times", tag, n));
    }
    // Cable cores: known cable, listed core, one connection per core.
    let mut core_use: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    let cores = openecraft_core::netlist::wire_cores(connections);
    for (ni, net) in open.nets.iter().enumerate() {
        for (pi, id) in &net.wires {
            let Some(w) = prj.pages[*pi].wires.iter().find(|w| w.id == *id) else { continue };
            let (cable, core) = cores.get(&(*pi, w.id)).copied().unwrap_or((&w.cable, &w.core));
            if cable.is_empty() {
                continue;
            }
            let at = Some((*pi, w.id));
            match prj.cable(cable) {
                None => v.push(openecraft_core::issue!(Severity::Error, at, "Wire assigned to unknown cable {}", cable)),
                Some(_) if core.is_empty() => v.push(openecraft_core::issue!(Severity::Warning, at, "{}: wire without core designation", cable).discriminated("")),
                Some(c) if !c.core_list().iter().any(|k| k == core) => {
                    v.push(openecraft_core::issue!(Severity::Warning, at, "{}: core {} is not a core of the cable ({})", cable, core, c.cores).discriminated(core.to_string()))
                }
                Some(_) => {}
            }
            let users = core_use.entry((cable.to_string(), core.to_string())).or_default();
            if !users.contains(&ni) {
                users.push(ni);
            }
        }
    }
    for ((cable, core), nets) in &core_use {
        if nets.len() > 1 && !core.is_empty() {
            let at = open.nets[nets[1]].wires.first().copied();
            v.push(openecraft_core::issue!(Severity::Error, at, "{}: core {} used for {} connections", cable, core, nets.len()).discriminated(core.clone()));
        }
    }
    // Wire numbers: one per connection (or wire), not shared by different potentials.
    let mut by_number: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    let points = openecraft_core::conndef::Index::all(prj);
    let units = openecraft_core::wirenum::units(prj, open);
    for net in &units {
        let numbers = openecraft_core::wirenum::numbers_in(prj, &points, net);
        let at = net.wires.first().copied();
        // Those of points placed by hand are reported by `conflicting_definition_points`.
        let by_hand = || openecraft_core::conndef::definition_points_of(&points, &net.wires).iter().any(|c| !c.hidden && !c.number.is_empty());
        if numbers.len() > 1 && !by_hand() {
            v.push(openecraft_core::issue!(Severity::Warning, at, "Different wire numbers in one connection: {}", numbers.join(", ")));
        }
        let potential = net.pins.first().and_then(|p| nl.pin_net.get(&(prj.pages[p.page].symbols[p.sym].id, p.pin)).copied());
        let number = openecraft_core::wirenum::number_in(prj, &points, net);
        if let Some(pot) = potential.filter(|_| !number.is_empty()) {
            by_number.entry(number).or_default().insert(pot);
        }
    }
    // Feed-through terminals pass the number on: their sides carry one.
    for t in openecraft_core::wirenum::through(prj, &units) {
        let numbers: BTreeSet<String> = t.units.iter().map(|&u| openecraft_core::wirenum::number_in(prj, &points, &units[u])).filter(|n| !n.is_empty()).collect();
        if numbers.len() > 1 {
            let numbers: Vec<String> = numbers.into_iter().collect();
            v.push(openecraft_core::issue!(Severity::Warning, units[t.units[0]].wires.first().copied(), "Different wire numbers through the terminals of {}: {}", t.strip, numbers.join(", ")).discriminated(""));
        }
    }
    for (number, pots) in by_number.iter().filter(|(_, p)| p.len() > 1) {
        v.push(openecraft_core::issue!(Severity::Warning, None, "Wire number {} is used for {} different potentials", number, pots.len()));
    }
    // Device tags need a device name after the structure.
    for (pi, pg) in prj.pages.iter().enumerate() {
        for s in pg.symbols.iter().filter(|s| !s.tag.is_empty()) {
            if openecraft_core::structure::Dt::parse(&s.tag).name.is_empty() {
                v.push(openecraft_core::issue!(Severity::Error, Some((pi, s.id)), "{}: device tag without device name", s.tag).discriminated(""));
            }
        }
    }
    v
}

/// The core rows and shields of the cables: a row of a core the cable lacks, a core that carries a connection
/// not drawn, a connection carried by two cores, a core of a hose or pipe line on an electrical connection or of
/// another line on a hose, a group shield over a core the cable lacks, a drawn shield that does not fit its cable, a connection
/// on a core of another pair than its definition point names, and what does not fit of the shield points.
fn check_cable_cores(prj: &Project, open: &Netlist, connections: &[openecraft_core::netlist::Connection]) -> Vec<Issue> {
    let drawn: BTreeSet<connection::ConnectionKey> = connections.iter().map(|c| c.key).collect();
    // The hoses only where a line is one: they cost a walk of every fluid net.
    let hoses: BTreeSet<connection::ConnectionKey> = if prj.cables.iter().any(|c| c.media.is_fluid()) { openecraft_core::fluid::hose_keys(prj, open).into_iter().collect() } else { BTreeSet::new() };
    let mut carried: BTreeMap<connection::ConnectionKey, Vec<u64>> = BTreeMap::new();
    let mut v = Vec::new();
    for c in &prj.cables {
        let names = c.core_list();
        for r in &c.core_rows {
            if !names.contains(&r.name) {
                v.push(openecraft_core::issue!(Severity::Warning, None, "{}: core {} has data but is not a core of the cable", c.tag, r.name).about([c.id, r.id]).discriminated(r.id.to_string()));
            }
            let Some(key) = r.connection else { continue };
            let (own, other) = if c.media.is_fluid() { (&hoses, &drawn) } else { (&drawn, &hoses) };
            if other.contains(&key) {
                v.push(openecraft_core::issue!(Severity::Warning, None, "{}: core {} carries connection {} of another medium than the line", c.tag, r.name, key).about([c.id, r.id]).discriminated(r.id.to_string()));
            } else if !own.contains(&key) {
                v.push(openecraft_core::issue!(Severity::Warning, None, "{}: core {} carries connection {}, which is not drawn", c.tag, r.name, key).about([c.id, r.id]).discriminated(r.id.to_string()));
            }
            carried.entry(key).or_default().push(r.id);
        }
        let mut pairs: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
        for core in &names {
            pairs.entry(line::pair_number(c.pair_of(core))).or_default().push(core);
        }
        for (pair, cores) in pairs.iter().filter(|(pair, cores)| !pair.is_empty() && cores.len() == 1) {
            v.push(openecraft_core::issue!(Severity::Warning, None, "{}: pair {} has only the core {}", c.tag, pair, cores[0]).about([c.id]).discriminated(pair.to_string()));
        }
        for s in c.shields.iter().filter(|s| s.extent == line::ShieldExtent::Group) {
            if s.cores.iter().any(|id| !c.core_rows.iter().any(|r| r.id == *id && names.contains(&r.name))) {
                v.push(openecraft_core::issue!(Severity::Warning, None, "{}: shield {} covers a core the cable does not have", c.tag, s.id).about([c.id, s.id]).discriminated(s.id.to_string()));
            }
        }
    }
    if prj.pages.iter().any(|pg| pg.conn_defs.iter().any(|c| !c.pair.is_empty())) {
        let pairs = openecraft_core::core_rules::PairsAsked::new(prj);
        for c in connections.iter().filter(|c| !c.core.is_empty() && c.joint.is_empty()) {
            let asked = pairs.of(c);
            if prj.cable(&c.cable).is_some_and(|cable| !asked.is_empty() && line::pair_number(cable.pair_of(&c.core)) != line::pair_number(asked)) {
                v.push(openecraft_core::issue!(Severity::Warning, c.wires.first().copied(), "{}: core {} is not of pair {}, which a definition point of its connection names", c.cable, c.core, asked).discriminated(c.key.to_string()));
            }
        }
    }
    v.extend(openecraft_core::shield_symbol::problems(prj, connections));
    for (key, cores) in carried.iter().filter(|(_, cores)| cores.len() > 1) {
        v.push(openecraft_core::issue!(Severity::Error, None, "Connection {} is carried by {} cores", key, cores.len()).about(cores.iter().copied()).discriminated(key.to_string()));
    }
    v.extend(openecraft_core::shield_point::problems(prj));
    v
}

/// The cables whose number of cores differs from the cores their part names (`Cores` of the part).
fn check_core_count(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    for c in prj.cables.iter().filter(|c| !c.part.is_empty()) {
        let Some(want) = prj.parts.iter().find(|p| p.number == c.part).and_then(|p| p.tech_value("Cores")).map(|t| t.split_whitespace().count()) else { continue };
        let have = c.core_list().len();
        if want > 0 && want != have {
            v.push(openecraft_core::issue!(Severity::Warning, None, "{}: {} cores, its part {} has {}", c.tag, have, c.part, want).about([c.id]));
        }
    }
    v
}

/// Potential definitions and the colours / cross-sections of the connections.
fn check_potentials(prj: &Project, nl: &Netlist, open: &Netlist) -> Vec<Issue> {
    use openecraft_core::potentials::{is_protective, joined_net, normalize_color, props_of, runs, sets_values, short_between, Source};
    let mut v = Vec::new();
    let mut names: HashMap<&str, usize> = HashMap::new();
    for d in &prj.potentials {
        *names.entry(d.name.as_str()).or_default() += 1;
    }
    for (name, n) in names.iter().filter(|(_, n)| **n > 1) {
        v.push(openecraft_core::issue!(Severity::Error, None, "Potential {} defined {} times", name, n));
    }
    for d in &prj.potentials {
        for c in d.counters.iter().filter(|c| prj.potential(c).is_none()) {
            v.push(openecraft_core::issue!(Severity::Warning, None, "{} names the counter potential {}, which is no defined potential", d.name, c));
        }
    }
    for w in openecraft_core::potentials::wrong_pairs(prj, nl) {
        v.push(openecraft_core::issue!(Severity::Warning, Some(w.at), "{} is connected to {} and {}, which is no counter potential of {}", w.tag, w.potential, w.other, w.potential));
    }
    if !prj.potentials.is_empty() {
        let mut undefined: BTreeMap<String, (usize, u64)> = BTreeMap::new();
        for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
            for s in &pg.symbols {
                let pot = prj.symbol(&s.sym).map(|d| s.func(&d) == Func::Potential).unwrap_or(false);
                if pot && !s.label.is_empty() && prj.potential(&s.label).is_none() {
                    undefined.entry(s.label.clone()).or_insert((pi, s.id));
                }
            }
        }
        for (name, at) in undefined {
            v.push(openecraft_core::issue!(Severity::Info, Some(at), "Potential {} has no definition (Connections › Potentials)", name));
        }
    }
    for (pi, pg) in prj.pages.iter().enumerate() {
        for w in pg.wires.iter().filter(|w| !w.class.is_empty() && prj.connection_class(&w.class).is_none()) {
            v.push(openecraft_core::issue!(Severity::Warning, Some((pi, w.id)), "Wire refers to unknown connection class {}", w.class));
        }
    }
    v.extend(check_pole_pairs(prj));
    // Each run of a connection: a value set on a wire reaches only the wires joined to it.
    let mut parts = Vec::new();
    for net in open.nets.iter().filter(|n| !n.fluid && !n.wires.is_empty()) {
        let wires = openecraft_core::wirenum::wires_of(prj, net);
        if wires.iter().any(|w| !w.cable.is_empty()) {
            continue;
        }
        if wires.iter().any(|w| sets_values(w)) {
            parts.extend(runs(prj, net).into_iter().map(|run| (net, std::borrow::Cow::Owned(run))));
        } else {
            parts.push((net, std::borrow::Cow::Borrowed(net)));
        }
    }
    for (net, run) in &parts {
        let Some(&(pi, wid)) = run.wires.first() else { continue };
        let at = Some((pi, wid));
        let p = props_of(prj, nl, run);
        let protective = match joined_net(nl, &p.potential) {
            Some(n) if short_between(prj, n).is_some() => continue,
            // The joined name has no definition: nobody chose this colour.
            Some(_) if p.color_source == Source::Default => continue,
            // Behind a pole it is no protective conductor (`passed_potential`).
            Some(_) if p.passed => false,
            Some(n) => {
                let symbols = || n.labels.iter().filter(|l| l.1).map(|l| is_protective(prj, &l.0));
                // 0V or N on PE: the net does not tell which of its wires are protective conductors.
                if symbols().any(|p| p) && !symbols().all(|p| p) {
                    continue;
                }
                symbols().all(|p| p)
            }
            None => is_protective(prj, &p.potential),
        };
        let color = normalize_color(&p.color);
        if protective {
            if !color.is_empty() && color != "GNYE" {
                v.push(openecraft_core::issue!(Severity::Error, at, "Protective conductor {} with wire colour {} (must be GNYE)", p.potential, p.color));
            }
        } else if color == "GNYE" {
            let name = if p.potential.is_empty() { net.name.clone() } else { p.potential.clone() };
            v.push(openecraft_core::issue!(Severity::Error, at, "Wire colour GNYE is reserved for protective conductors ({})", name));
        }
        // Behind the poles of a device (a branch after its circuit breaker) a value of its
        // own is chosen for the branch, not a deviation from the potential.
        let Some(def) = prj.potential(&p.potential).filter(|_| !p.passed) else { continue };
        if p.color_source == Source::Manual && !def.color.is_empty() && color != normalize_color(&def.color) {
            v.push(openecraft_core::issue!(Severity::Warning, at, "{}: wire colour {} differs from the potential definition ({})", def.name, p.color, def.color));
        }
        let mm2 = openecraft_core::production::cross_section_mm2;
        if p.cross_section_source == Source::Manual && !def.cross_section.is_empty() && mm2(&p.cross_section) != mm2(&def.cross_section) {
            v.push(openecraft_core::issue!(Severity::Warning, at, "{}: cross-section {} differs from the potential definition ({})", def.name, p.cross_section, def.cross_section));
        }
    }
    v
}

/// Protective and switching devices whose function definition passes the potential on but has no
/// pair for the connection points of the symbol: the wires after them fall back to the project
/// default. One issue per definition and symbol, at the first device. Only an assigned definition
/// can miss them: the symbols of the built-in ones have their pairs. Single-line symbols have no
/// poles to pair.
fn check_pole_pairs(prj: &Project) -> Vec<Issue> {
    use openecraft_core::functions::{of_symbol, passes_potential_by_default, passes_through};
    use openecraft_core::parts::FnKind;
    let mut v = Vec::new();
    let mut seen: BTreeSet<(&str, &str)> = BTreeSet::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        for s in pg.symbols.iter().filter(|s| !s.is_placement() && !prj.function_of(s).function_def.is_empty()) {
            let protective = |k: FnKind| passes_potential_by_default(k) && !passes_through(k) && k != FnKind::CurrentTransformer;
            let Some(d) = of_symbol(prj, s).filter(|d| protective(d.kind) && d.passes_potential()) else { continue };
            let Some(def) = prj.symbol(&s.sym).filter(|def| def.pins.len() > 1 && def.category != openecraft_core::symbols::Category::SingleLine) else { continue };
            let paired = (0..def.pins.len()).any(|pin| openecraft_core::potentials::potential_partner(prj, s, pin).is_some());
            if !paired && seen.insert((d.key.as_str(), s.sym.as_str())) {
                v.push(openecraft_core::issue!(Severity::Warning, Some((pi, s.id)), "{}: function definition {} declares no pairs that fit the connection points, the potential stops there", s.tag, d.title()).discriminated(d.key.clone()));
            }
        }
    }
    v
}

/// Jumper links that are loose, run in a circle or have a kind their terminal does not take,
/// terminal parts of a strip no terminal uses, PLC addresses and symbolic addresses used more than once, safety channel pairs without one active point.
fn check_strips_and_plc(prj: &Project, nl: &Netlist) -> Vec<Issue> {
    use openecraft_core::strips::LinkProblem;
    let mut v = Vec::new();
    // A finding with the terminals it is about and its place at the first one, so that a check of the
    // strip alone finds it and a click leads there.
    let pages = std::cell::LazyCell::new(|| prj.pages.iter().enumerate().flat_map(|(page, p)| p.symbols.iter().map(move |s| (s.id, page))).collect::<HashMap<u64, usize>>());
    let at_terminals = |severity, message: String, ids: Vec<u64>| {
        let place = ids.first().and_then(|id| Some((*pages.get(id)?, *id)));
        Issue::plain(severity, message, place).about(ids)
    };
    // Once for all strips.
    let (tags, pieces) = (openecraft_core::strips::strip_tags(prj), prj.pieces());
    let _kept = openecraft_core::strips::keep_strips(prj, &tags.iter().map(String::as_str).collect());
    for strip in prj.strips.keys() {
        let chains = openecraft_core::strips::chains(prj, strip);
        for p in openecraft_core::strips::link_problems(prj, strip) {
            v.push(match p {
                LinkProblem::Loose { key: Some(key), ids } => openecraft_core::issue!(Severity::Warning, None, "{}: a jumper of terminal {} ends at a terminal that is not on the strip", strip, key).about(ids).discriminated("loose"),
                LinkProblem::Loose { key: None, .. } => openecraft_core::issue!(Severity::Warning, None, "{}: a jumper joins no terminals of the strip", strip).discriminated(format!("{strip}|loose")),
                LinkProblem::Cycle { number, ids } => openecraft_core::issue!(Severity::Warning, None, "{}: the links of jumper {} run in a circle", strip, number).about(ids).discriminated("cycle"),
                LinkProblem::Refused { key, kind, id } => openecraft_core::issue!(Severity::Warning, None, "{}: terminal {} does not take jumpers of kind {}", strip, key, kind.code()).about([id]).discriminated(kind.code()),
            });
        }
        for j in openecraft_core::strips::strip_jumpers(prj, strip) {
            let Some(message) = j.problem_text(strip) else { continue };
            let severity = if j.problem == Some(openecraft_core::strips::JumperProblem::NoPart) { Severity::Info } else { Severity::Warning };
            v.push(at_terminals(severity, message, chains.iter().find(|c| c.number == j.number).map(|c| c.ids.clone()).unwrap_or_default()));
        }
        v.extend(openecraft_core::strips::level_findings_with(prj, strip, &pieces).into_iter().map(|(m, ids)| at_terminals(Severity::Warning, m, ids)));
    }
    // A strip without data of its own can have areas with a part and distributed terminals too.
    let drawn: BTreeSet<&str> = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| (s.area_start || s.is_piece()) && !prj.strips.contains_key(&s.tag)).map(|s| s.tag.as_str()).collect();
    for strip in drawn {
        let of_areas = openecraft_core::strips::areas::findings(prj, strip);
        let of_pieces = openecraft_core::strips::distributed::findings(prj, strip, &pieces);
        v.extend(of_areas.into_iter().chain(of_pieces).map(|(m, ids)| at_terminals(Severity::Warning, m, ids)));
    }
    for (page, s) in openecraft_core::netlist::opened_terminals(prj) {
        let name = format!("{}:{}", s.tag, prj.terminal_key(s));
        v.push(openecraft_core::issue!(Severity::Info, Some((page, s.id)), "Terminal {} is open: its sides are separate nets; protection, cable sizing, loads and short circuit are calculated with it closed", name).discriminated("opened"));
    }
    for tag in prj.devices.keys() {
        for (id, part) in openecraft_core::strips::unused_terminal_parts(prj, tag) {
            v.push(openecraft_core::issue!(Severity::Info, None, "{}: no terminal uses part {}, it is missing from the bill of materials", tag, part).about([id]).discriminated(part));
        }
    }
    for (addr, points) in openecraft_core::plc::duplicate_addresses(prj, nl) {
        let mut cards: Vec<&str> = points.iter().map(|p| p.card.as_str()).collect();
        cards.dedup();
        if cards.len() > 1 {
            v.push(openecraft_core::issue!(Severity::Error, Some((points[1].page, points[1].id)), "PLC address {} used on several cards: {}", addr, cards.join(", ")).discriminated(addr.to_string()));
        } else {
            v.push(openecraft_core::issue!(Severity::Error, Some((points[1].page, points[1].id)), "PLC address {} used {} times on card {}", addr, points.len(), cards[0]).discriminated(format!("{addr}|{}", points.len())));
        }
    }
    for (symbol, points) in openecraft_core::plc::duplicate_symbols(prj, nl) {
        let addresses: Vec<&str> = points.iter().map(|p| p.address.as_str()).collect();
        v.push(openecraft_core::issue!(Severity::Error, Some((points[1].page, points[1].id)), "Symbolic address {} used by {} points: {}", symbol, points.len(), addresses.join(", ")).discriminated(format!("symbol|{symbol}")));
    }
    for (symbol, addresses) in openecraft_core::plc::duplicate_free_symbols(prj, nl) {
        v.push(openecraft_core::issue!(Severity::Error, None, "Symbolic address {} used by {} points: {}", symbol, addresses.len(), addresses.join(", ")).discriminated(format!("free symbol|{symbol}")));
    }
    let points = openecraft_core::plc::points(prj, nl);
    for ((card, channel), pair) in openecraft_core::plc::safety_pairs(&points) {
        let active = pair.iter().filter(|p| p.active).count();
        let at = Some((pair[0].page, pair[0].id));
        let ids = pair.iter().map(|p| p.id);
        if active == 0 {
            v.push(openecraft_core::issue!(Severity::Warning, at, "Safety channel pair {} of card {} has no active point", channel, card).about(ids).discriminated(format!("safety|{card}|{channel}")));
        } else if active > 1 {
            v.push(openecraft_core::issue!(Severity::Warning, at, "Safety channel pair {} of card {} has {} active points", channel, card, active).about(ids).discriminated(format!("safety|{card}|{channel}|{active}")));
        }
    }
    v
}

/// Ducts above the fill limit (warning) or close to it (above 80 % of it, hint); too
/// small for their wires to lie side by side (error).
fn check_duct_fill(prj: &Project, fill: &[panel::DuctFill]) -> Vec<Issue> {
    let limit = prj.layout.duct_fill_limit;
    let mut v = Vec::new();
    for f in fill {
        let duct = prj.layout.enclosures[f.enclosure].item(f.duct);
        if let Some((width, depth)) = duct.map(panel::duct_inside) {
            if !panel::duct_lanes(width, depth, &f.diameters).1 {
                let at = fill_spot(prj, f);
                let name = &prj.layout.enclosures[f.enclosure].name;
                let message = tr_fmt!("{}: cable duct at {} mm too small: its {} wires cannot be routed side by side", name, format!("{:.0} / {:.0}", at.x, at.y), f.diameters.len());
                v.push(Issue::plain(Severity::Error, message, None));
                continue;
            }
        }
        let severity = if f.percent > limit {
            Severity::Warning
        } else if f.percent > 0.8 * limit {
            Severity::Info
        } else {
            continue;
        };
        let at = fill_spot(prj, f);
        let name = &prj.layout.enclosures[f.enclosure].name;
        let message = tr_fmt!(
            "{}: cable duct at {} mm filled {} % (limit {} %)",
            name,
            format!("{:.0} / {:.0}", at.x, at.y),
            format!("{:.0}", f.percent),
            format!("{limit:.0}")
        );
        v.push(Issue::plain(severity, message, None));
    }
    v
}

/// Enclosures that get too warm without cooling (rooms are not calculated).
fn check_climate(prj: &Project) -> Vec<Issue> {
    use openecraft_core::climate::Cooling;
    let mut v = Vec::new();
    for e in prj.layout.enclosures.iter().filter(|e| !e.is_room()) {
        let r = openecraft_core::climate::calculate(prj, e);
        if r.cooling != Cooling::None {
            // The kind of cooling, not the name of the enclosure or the translated text: the key stays after a rename and in every language.
            let kind = match r.cooling {
                Cooling::None => "",
                Cooling::Fan(_) => "fan",
                Cooling::HeatExchanger(_) => "heat_exchanger",
                Cooling::CoolingUnit(_) => "cooling_unit",
            };
            let found = openecraft_core::issue!(Severity::Warning, None, "{}: {} W power loss heat the enclosure to {} °C (highest {} °C): {} needed", e.name, format!("{:.0}", r.loss), format!("{:.0}", r.inside), format!("{:.0}", e.climate.inside_max), r.cooling.text());
            v.push(found.about([e.id]).discriminated(kind));
        }
    }
    v
}

/// Enclosures whose maker's part has a 3D model of another size, which the 3D view does
/// not use ([`panel::unused_model_size`]); at the enclosure's mounting layout page.
fn check_enclosure_models(prj: &Project) -> Vec<Issue> {
    let mm = |s: [f32; 3]| format!("{:.0} x {:.0} x {:.0}", s[0], s[1], s[2]);
    prj.layout
        .enclosures
        .iter()
        .filter_map(|e| {
            let size = panel::unused_model_size(prj, e)?;
            let target = prj.pages.iter().position(|pg| pg.kind.enclosure() == Some(e.id)).map(|pi| (pi, 0));
            let found = openecraft_core::issue!(Severity::Warning, target, "{}: the 3D model of {} is {} mm, the enclosure {} mm: it is not used, the 3D view shows plain walls", e.name, e.part, mm(size), mm([e.width, e.height, e.depth]));
            Some(found.about([e.id]).discriminated(format!("{}|{}|{}", e.part, mm(size), mm([e.width, e.height, e.depth]))))
        })
        .collect()
}

/// Hoses, fluid device groups, electro-fluid links, P&ID instruments and PCT loops of
/// the pre-planning.
fn check_fluid_and_process(prj: &Project, idx: &Index, open: &Netlist, routing: &openecraft_core::routing3d::Routing) -> Vec<Issue> {
    let fluid = openecraft_core::fluid::problems(prj, open, &routing.hoses(prj, open)).into_iter().chain(openecraft_core::electrofluid::problems(prj, idx)).map(|(severity, message, target)| Issue::plain(severity, message, target));
    let process = openecraft_core::process::problems(prj, idx).into_iter().map(|(message, warning, target)| Issue::plain(if warning { Severity::Warning } else { Severity::Info }, message, target));
    fluid.chain(process).collect()
}

/// Wires changed after they were wired, and problems reported from the workshop.
fn check_wiring_marks(prj: &Project, wiring: &[RoutedWire]) -> Vec<Issue> {
    let mut v = Vec::new();
    for w in wiring {
        match openecraft_core::wiring::status(prj, w) {
            openecraft_core::wiring::Status::Changed => v.push(openecraft_core::issue!(Severity::Warning, None, "Wire {} – {} changed after it was wired", w.from, w.to)),
            openecraft_core::wiring::Status::OneEndChanged(_) => v.push(openecraft_core::issue!(Severity::Warning, None, "Wire {} – {} changed after one end of it was connected", w.from, w.to)),
            openecraft_core::wiring::Status::Problem => {
                let note = openecraft_core::wiring::mark_of(prj, w).map(|m| m.note.clone()).unwrap_or_default();
                v.push(openecraft_core::issue!(Severity::Warning, None, "Wiring problem {} – {}: {}", w.from, w.to, note));
            }
            _ => {}
        }
    }
    let stale = openecraft_core::wiring::stale(prj, wiring).len();
    if stale > 0 {
        v.push(openecraft_core::issue!(Severity::Info, None, "{} wiring marks belong to wires that no longer exist", stale).fixed_by(quick_fix(tr_const!("Remove the wiring marks of wires that no longer exist"), &[], "remove_old_wiring_marks", json!({}))));
    }
    v
}

/// Twin ferrules: each takes two wires of the same cross-section.
fn check_twin_ferrules(prj: &Project, ends: &openecraft_core::production::Ends) -> Vec<Issue> {
    use openecraft_core::production::{cross_section_mm2, Termination};
    let mut points: Vec<&str> = ends.points().collect();
    points.sort_by(|a, b| openecraft_core::model::natural_cmp(a, b));
    let mut v = Vec::new();
    for at in points {
        let wires = ends.wires_at(at);
        let twins: Vec<&(String, String)> = wires.iter().filter(|(o, _)| ends.kind(prj, at, o) == Termination::TwinFerrule).collect();
        if twins.is_empty() {
            continue;
        }
        if wires.len() > 2 {
            v.push(openecraft_core::issue!(Severity::Warning, None, "Twin ferrule at {}: {} wires end there, it takes two", at, wires.len()));
        } else if twins.len() < 2 {
            v.push(openecraft_core::issue!(Severity::Warning, None, "Twin ferrule at {} is not shared with a second wire", at));
        } else if cross_section_mm2(&twins[0].1) != cross_section_mm2(&twins[1].1) {
            v.push(openecraft_core::issue!(Severity::Warning, None, "Twin ferrule at {} joins wires of {} and {}", at, twins[0].1, twins[1].1));
        }
    }
    v
}

/// Motors that turn backwards though no contactor reverses them: intended, or two wires swapped.
fn check_motor_rotation(prj: &Project, nl: &Netlist) -> Vec<Issue> {
    openecraft_core::electrical::reversed_motors(prj, nl)
        .into_iter()
        .map(|m| {
            let [u, v, w] = m.phases;
            openecraft_core::issue!(Severity::Info, Some(m.target), "{} turns anticlockwise: {}, {} and {} at U, V and W, and no contactor exchanges them", m.tag, u, v, w)
        })
        .collect()
}

/// Wire ends of the panel that should get a ferrule, but no ferrule of the colour code
/// takes their cross-section: they are missing in the bill of materials.
fn check_ferrule_sizes(prj: &Project, ends: &openecraft_core::production::Ends, wiring: &[openecraft_core::panel::RoutedWire]) -> Vec<Issue> {
    use openecraft_core::production::Termination;
    let mut v = Vec::new();
    for w in wiring {
        for (at, to) in [(&w.from, &w.to), (&w.to, &w.from)] {
            let Some(t) = ends.end(prj, at, to, &w.cross_section).filter(|t| t.missing() && !t.shared) else { continue };
            match t.kind {
                Termination::Ferrule => v.push(openecraft_core::issue!(Severity::Warning, None, "No ferrule for {} at {} (wire to {})", w.cross_section, at, to)),
                Termination::TwinFerrule => v.push(openecraft_core::issue!(Severity::Warning, None, "No twin ferrule for {} at {} (wire to {})", w.cross_section, at, to)),
                _ => {}
            }
        }
    }
    v
}

/// The side of connection point `pin` of a terminal: 1 at the top (external), 2 at the
/// bottom (internal), also for terminals with more than one clamp a side.
fn terminal_side(def: &openecraft_core::symbols::SymbolDef, pin: usize) -> usize {
    usize::from(def.pins.get(pin).is_some_and(|p| p.pos.y > 0.0)) + 1
}

/// The clamp of connection point `pin` of a terminal as messages name it: its side
/// (`2`), and which clamp of the side where it has more than one (`2.1`).
fn clamp_name(def: &openecraft_core::symbols::SymbolDef, pin: usize) -> String {
    let side = terminal_side(def, pin);
    let pins = def.side_pins(side == 2);
    match pins.iter().position(|&p| p == pin) {
        Some(k) if pins.len() > 1 => format!("{side}.{}", k + 1),
        _ => side.to_string(),
    }
}

/// The drawing that stands for the clamp at `end` where it is a connection point of a piece of a terminal (roadmap F08.9),
/// else `end`: a clamp is one, on however many pages wires are drawn to it. A point with a designation is that of the
/// terminal or of the first piece that shows it, one without is that of the terminal at its place. `pieces`:
/// [`openecraft_core::model::Project::pieces`], read once for all ends.
fn at_terminal(prj: &Project, pieces: &std::collections::HashMap<u64, Vec<(usize, usize)>>, end: PinRef) -> PinRef {
    let s = &prj.pages[end.page].symbols[end.sym];
    if !s.is_piece() {
        return end;
    }
    let own = || {
        let (page, f) = prj.function_place(s)?;
        let sym = prj.pages[page].symbols.iter().position(|x| x.id == f.id)?;
        let Some(name) = s.pins.get(end.pin).filter(|n| !n.is_empty()) else {
            // As the netlist joins them ([`openecraft_core::model::Project::pieces`]).
            return Some(PinRef { page, sym, pin: end.pin.min(f.pins.len().checked_sub(1)?) });
        };
        let further = pieces.get(&f.id).into_iter().flatten().map(|&(page, sym)| (page, sym, &prj.pages[page].symbols[sym]));
        std::iter::once((page, sym, f)).chain(further).find_map(|(page, sym, x)| Some(PinRef { page, sym, pin: x.pins.iter().position(|n| n == name)? }))
    };
    own().unwrap_or(end)
}

/// The clamp of connection point `pin` of the terminal drawn as `s`, as messages name it: a piece shows further points of the
/// part, named by their designation, the terminal itself has sides ([`clamp_name`]).
fn terminal_clamp_name(s: &openecraft_core::model::SymbolInst, def: &openecraft_core::symbols::SymbolDef, pin: usize) -> String {
    match s.pins.get(pin).filter(|n| s.is_piece() && !n.is_empty()) {
        Some(name) => name.clone(),
        None => clamp_name(def, pin),
    }
}

/// The connection point of a part at end `end` of a connection, if the part tells the
/// wires its clamp takes: where it is (`-A1:X80.1`, `X1:5 (2)` for the second side of
/// terminal 5) and the point.
fn clamp_at(prj: &Project, end: PinRef) -> Option<(String, openecraft_parts::ConnectionPoint)> {
    let s = &prj.pages[end.page].symbols[end.sym];
    let def = prj.symbol(&s.sym)?;
    if s.tag.is_empty() {
        return None;
    }
    let (parts, pin, at) = match def.func {
        Func::Potential | Func::Interruption => return None,
        Func::Terminal => {
            // A side of the terminal itself is none of a piece that shows points of its own.
            let named = s.pins.get(end.pin).filter(|n| s.is_piece() && !n.is_empty()).cloned();
            let side = named.unwrap_or_else(|| terminal_side(&def, end.pin).to_string());
            // A terminal on an upper level has the part of the block it stands on.
            let function = prj.function_of(s);
            let base = function.own_level().and_then(|_| openecraft_core::model::terminal_blocks::base(prj, function)).unwrap_or(function);
            let part = openecraft_core::strips::part_of_terminal(prj, base)?;
            let at = format!("{}:{} ({})", s.tag, prj.terminal_key(s), terminal_clamp_name(s, &def, end.pin));
            (vec![part], side, at)
        }
        _ => {
            let pin = s.pins.get(end.pin).filter(|p| !p.is_empty())?.clone();
            (openecraft_core::parts::device_parts(prj, None, &s.tag), pin.clone(), format!("{}:{pin}", s.tag))
        }
    };
    let point = parts.iter().flat_map(|p| &p.connection_points).find(|c| c.pin == pin && c.has_wire_limits())?;
    Some((at, point.clone()))
}

/// Wires at the connection points of parts that tell the wires their clamps take (EPLAN
/// parts data): more wires than the clamp takes, conductors too thin or too thick.
fn check_clamp_wires(prj: &Project, conns: &[openecraft_core::netlist::Connection]) -> Vec<Issue> {
    use openecraft_core::production::cross_section_mm2;
    /// The point, the symbol showing it and the cross-sections of its wires.
    type Clamp = (openecraft_parts::ConnectionPoint, (usize, u64), Vec<String>);
    let pieces = prj.pieces();
    let tags = openecraft_core::strips::strip_tags(prj);
    let _kept = openecraft_core::strips::keep_strips(prj, &tags.iter().map(String::as_str).collect());
    let mut points: BTreeMap<String, Clamp> = BTreeMap::new();
    for c in conns.iter().filter(|c| c.joint.is_empty()) {
        for end in [c.a, c.b].map(|end| at_terminal(prj, &pieces, end)) {
            if let Some((at, point)) = clamp_at(prj, end) {
                let target = (end.page, prj.pages[end.page].symbols[end.sym].id);
                points.entry(at).or_insert_with(|| (point, target, Vec::new())).2.push(c.cross_section.clone());
            }
        }
    }
    let mut v = Vec::new();
    for (at, (point, target, wires)) in points {
        let target = Some(target);
        // The point of its device without the tag (`X80.1`, `5 (2)`): the key stays when the device is renamed.
        let clamp = at.split_once(':').map_or(at.as_str(), |(_, c)| c).to_string();
        if point.max_wires > 0 && wires.len() > point.max_wires as usize {
            v.push(openecraft_core::issue!(Severity::Warning, target, "{}: {} wires end there, the connection point takes {}", at, wires.len(), point.max_wires).discriminated(format!("{clamp}|{}", wires.len())));
        }
        let mut seen = BTreeSet::new();
        for cs in wires {
            let Some(mm2) = cross_section_mm2(&cs) else { continue };
            if !seen.insert(cs.clone()) {
                continue;
            }
            if point.min_cross_section > 0.0 && mm2 < point.min_cross_section - 1e-4 {
                v.push(openecraft_core::issue!(Severity::Warning, target, "{}: a wire of {} mm² is thinner than the connection point takes (at least {} mm²)", at, mm2, point.min_cross_section).discriminated(format!("{clamp}|{cs}")));
            } else if point.max_cross_section > 0.0 && mm2 > point.max_cross_section + 1e-4 {
                v.push(openecraft_core::issue!(Severity::Warning, target, "{}: a wire of {} mm² is thicker than the connection point takes (at most {} mm²)", at, mm2, point.max_cross_section).discriminated(format!("{clamp}|{cs}")));
            }
        }
    }
    v
}

/// Terminals whose parts tell nothing about their clamps take one wire per connection
/// point: two wires at one side of such a terminal want a terminal with more connection
/// points, a jumper or a twin ferrule (hint at the terminal: drawings often show a
/// T at the terminal where the wires are joined elsewhere). Two wires sharing a twin
/// ferrule are fine.
fn check_terminal_clamps(prj: &Project, conns: &[openecraft_core::netlist::Connection], ends: &openecraft_core::production::Ends) -> Vec<Issue> {
    let tags = openecraft_core::strips::strip_tags(prj);
    let _kept = openecraft_core::strips::keep_strips(prj, &tags.iter().map(String::as_str).collect());
    // The far ends of the wires at each clamp.
    let mut wires: BTreeMap<(usize, usize, usize), Vec<String>> = BTreeMap::new();
    let pieces = prj.pieces();
    for c in conns.iter().filter(|c| c.joint.is_empty()) {
        for (end, far) in [(c.a, c.b), (c.b, c.a)] {
            let end = at_terminal(prj, &pieces, end);
            let s = &prj.pages[end.page].symbols[end.sym];
            // A piece draws no function of its own.
            let terminal = s.is_piece() || prj.symbol(&s.sym).map(|d| s.func(&d)) == Some(Func::Terminal);
            if s.tag.is_empty() || !terminal || clamp_at(prj, end).is_some() {
                continue;
            }
            wires.entry((end.page, end.sym, end.pin)).or_default().push(pin_designation(prj, far));
        }
    }
    let mut v = Vec::new();
    for ((page, sym, pin), fars) in wires {
        let n = fars.len();
        if n < 2 {
            continue;
        }
        let here = pin_designation(prj, PinRef { page, sym, pin });
        if n == 2 && fars.iter().all(|f| ends.kind(prj, &here, f) == openecraft_core::production::Termination::TwinFerrule) {
            continue;
        }
        let s = &prj.pages[page].symbols[sym];
        let at = prj.symbol(&s.sym).map(|d| format!("{}:{} ({})", s.tag, prj.terminal_key(s), terminal_clamp_name(s, &d, pin))).unwrap_or_default();
        v.push(openecraft_core::issue!(Severity::Info, Some((page, s.id)), "{}: {} wires at one clamp of the terminal; use a terminal with more connection points, a jumper or a twin ferrule", at, n).discriminated(format!("{pin}|{n}")));
    }
    v
}

/// Items moved or changed after they were mounted, mounting problems and marks of
/// items that no longer exist.
fn check_mounting_marks(prj: &Project) -> Vec<Issue> {
    use openecraft_core::mounting::{self, Status};
    let mut v = Vec::new();
    for e in &prj.layout.enclosures {
        for it in &e.items {
            match mounting::status(prj, it) {
                // The item, not its title (its tag, translated) or the name of the enclosure: the key stays after a rename and in every language.
                Status::Changed => v.push(openecraft_core::issue!(Severity::Warning, None, "{}: {} changed after it was mounted", e.name, mounting::item_title(it)).about([it.id]).discriminated("")),
                Status::Problem => {
                    let note = mounting::mark_of(prj, it.id).map(|m| m.note.clone()).unwrap_or_default();
                    v.push(openecraft_core::issue!(Severity::Warning, None, "{}: mounting problem {}: {}", e.name, mounting::item_title(it), note).about([it.id]).discriminated(""));
                }
                _ => {}
            }
        }
    }
    let stale = mounting::stale(prj).len();
    if stale > 0 {
        v.push(openecraft_core::issue!(Severity::Info, None, "{} mounting marks belong to items that no longer exist", stale).fixed_by(quick_fix(tr_const!("Remove the mounting marks of items that no longer exist"), &[], "remove_old_mounting_marks", json!({}))));
    }
    v
}

/// Assigned connections that no longer exist, harnesses without wires.
fn check_harnesses(prj: &Project, an: &dyn Wired) -> Vec<Issue> {
    let mut v = Vec::new();
    // The harness and the arguments after its tag, the first one: the key stays when the harness is renamed.
    let named = |i: Issue, id: Option<u64>| {
        let by = i.args()[1..].join("|");
        i.about(id).discriminated(by)
    };
    for (tag, [a, b]) in openecraft_core::harness::stale(prj, an) {
        let id = prj.harnesses.iter().find(|h| h.tag == tag).map(|h| h.id);
        v.push(named(openecraft_core::issue!(Severity::Warning, None, "Harness {}: connection {} – {} does not exist in the schematic", tag, a, b), id));
    }
    for h in &prj.harnesses {
        if !an.connections().iter().any(|c| c.harness == h.tag) {
            v.push(named(openecraft_core::issue!(Severity::Info, None, "Harness {} has no wires", h.tag), Some(h.id)));
        }
        use openecraft_core::harness::topology::Problem;
        for p in openecraft_core::harness::topology::problems_in(prj, h, &an.harness_wires(prj, h), &an.harness_topology(prj, h)) {
            v.push(named(match p {
                Problem::DuplicateId(id) => openecraft_core::issue!(Severity::Error, None, "Harness {}: the id {} is used more than once", h.tag, id),
                Problem::UnknownNode(seg, node) => openecraft_core::issue!(Severity::Error, None, "Harness {}: segment {} ends at node {}, which does not exist", h.tag, seg, node),
                Problem::UnknownSegment(id, seg) => openecraft_core::issue!(Severity::Error, None, "Harness {}: {} lies on segment {}, which does not exist", h.tag, id, seg),
                Problem::OutOfRange(id) => openecraft_core::issue!(Severity::Warning, None, "Harness {}: the location of {} is outside the segment (0 … 1)", h.tag, id),
                Problem::ConnectorWithoutNode(dev) => openecraft_core::issue!(Severity::Warning, None, "Harness {}: connector {} is at no node of the topology", h.tag, dev),
                Problem::NotRouted(number, a, b) => openecraft_core::issue!(Severity::Warning, None, "Harness {}: wire {} ({} – {}) has no way through the segments", h.tag, number, a, b),
                Problem::SpaceGone => openecraft_core::issue!(Severity::Warning, None, "Harness {}: the enclosure it is laid out in is gone", h.tag),
                Problem::ItemGone(node) => openecraft_core::issue!(Severity::Warning, None, "Harness {}: the device node {} is mounted on is gone from the panel layout", h.tag, node),
                Problem::OutOfReach(dev) => openecraft_core::issue!(Severity::Warning, None, "Harness {}: connector {} stands in an enclosure the harness cannot reach from its own", h.tag, dev),
                Problem::CableApart(cable) => openecraft_core::issue!(Severity::Info, None, "Harness {}: cable {} is laid and measured on its own, not along the bundle", h.tag, cable),
                Problem::ByHand(a, b) => openecraft_core::issue!(Severity::Info, None, "Harness {}: the wire {} – {} runs in the bundle, its control points or frozen route are not used", h.tag, a, b),
                Problem::BendRadius(node, r, min) => openecraft_core::issue!(Severity::Warning, None, "Harness {}: bend radius {} mm at node {} is below the smallest bend radius {} mm of the bundle", h.tag, format!("{r:.0}"), node, format!("{min:.0}")),
            }, Some(h.id)));
        }
    }
    v
}

#[cfg(test)]
mod tests;
