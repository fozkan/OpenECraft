//! Level 20: a pump station generated from a configuration: a macro with components for the supply, each pump and an
//! enclosure heater, whose parameters decide how many pumps there are and how they start.

use super::*;
use crate::config::instances::generate;
use crate::macro_class::instances::{create, set_values, Given};
use crate::macros::{capture, Macro, MacroLibrary};
use crate::model::macro_class::{Component, Parameter, ParameterKind};
use crate::structure::Aspect;

const PHASES: [(f32, &str, &str); 5] = [(24.0, "L1", "pot_l1"), (32.0, "L2", "pot_l2"), (40.0, "L3", "pot_l3"), (48.0, "N", "pot_n"), (56.0, "PE", "pot_pe")];
/// The macro and its configuration.
pub(super) const STATION: &str = "Pump station";

pub(super) fn project() -> Project {
    let mut prj = Project { pages: Default::default(), ..Default::default() };
    prj.info = ProjectInfo {
        name: "Configured pump station".into(),
        description: "Pages generated from a macro\nwith components".into(),
        company: "OpenECraft".into(),
        creator: "OpenECraft".into(),
        date: "2026-12-24".into(),
        revision: "A".into(),
        ..Default::default()
    };
    prj.apply_preset(crate::potentials::Preset::Iec60204);
    prj.wire_colors = true;
    // Every page refers to the supply and the supply to every page, however many pumps there are.
    prj.xref.interruptions = crate::model::InterruptionMode::Star;
    prj.structures.define(Aspect::Function, "PU1", STATION);
    for n in 1..=4 {
        prj.structures.define(Aspect::Location, &format!("P{n}"), &format!("Pump {n}"));
    }
    let [general, station, reports] = ["General", STATION, "Reports"].map(|title| crate::sections::add(&mut prj, 0, title));
    let page = |prj: &mut Project, section: u64, name: &str, desc: &str, kind: PageKind| {
        let i = add_page(prj, name, desc, kind);
        prj.pages[i].section = section;
    };
    page(&mut prj, general, "1.1", "Cover sheet", PageKind::Cover);
    for (name, desc, kind) in [("3.1", "Terminal diagram", ReportKind::TerminalDiagram), ("3.2", "Device list", ReportKind::DeviceList), ("3.3", "Bill of materials", ReportKind::BillOfMaterials)] {
        page(&mut prj, reports, name, desc, PageKind::Report(kind.into()));
    }

    let id = create(&mut prj, &library(), STATION, STATION).expect("the macros of the station fit");
    let structure: Given = [("function".to_string(), Some("PU1".to_string()))].into();
    set_values(&mut prj, id, &Given::new(), &structure).expect("the station takes a function");
    prj.configuration.instances[0].section = station;
    generate(&mut prj, id).expect("the station is generated");
    number_wires(&mut prj);
    prj
}

/// The macro of the station with those it contains.
fn library() -> MacroLibrary {
    let parameter = |name: &str, kind, default: &str, values: &[&str]| Parameter { name: name.into(), kind, default: Some(default.into()), values: values.iter().map(|v| v.to_string()).collect() };
    let rules = |list: &[(&str, &str)]| list.iter().map(|(name, rule)| (name.to_string(), rule.to_string())).collect();
    let station = Macro {
        name: STATION.into(),
        description: "A supply, a feeder for each pump and an enclosure heater".into(),
        parameters: vec![
            parameter("pumps", ParameterKind::Number, "2", &["1", "2", "3", "4"]),
            parameter("power", ParameterKind::Number, "0.75", &["0.75", "1.5"]),
            parameter("heater", ParameterKind::Bool, "false", &[]),
        ],
        components: vec![
            Component { key: "supply".into(), macro_name: "Supply".into(), ..Default::default() },
            Component {
                key: "pump".into(),
                macro_name: "Pump feeder".into(),
                count: "pumps".into(),
                values: rules(&[("number", "index"), ("variant", "if(power > 1.1, \"SD\", \"DOL\")")]),
                structure: rules(&[("location", "join(\"\", \"P\", index)")]),
                ..Default::default()
            },
            Component { key: "heater".into(), macro_name: "Heater".into(), enable: "heater".into(), ..Default::default() },
        ],
        ..Default::default()
    };
    let mut lib = MacroLibrary { macros: vec![station] };
    lib.upsert_variant(drawn("Supply", "Infeed and 24 V supply", supply, &[("-F1", &["GEN.MCB-1P-C6"]), ("-T1", &["GEN.PS-24DC-5A"])]), "");
    lib.upsert_variant(
        drawn(
            "Pump feeder",
            "Pump {number}, direct on line",
            direct,
            &[
                ("-Q1", &["GEN.MPS-1.6-2.5A", "GEN.MPS-AUX-1NO1NC"]),
                ("-K1", &["GEN.CT-9A-24DC"]),
                ("-X1", &["GEN.TB-2.5", "GEN.TB-PE-2.5"]),
                ("-M1", &["GEN.MOT-0.75KW"]),
                ("-S1", &["GEN.PB-RD-1NC"]),
                ("-S2", &["GEN.PB-GN-1NO"]),
            ],
        ),
        "DOL",
    );
    lib.upsert_variant(
        drawn(
            "Pump feeder",
            "Pump {number}, star-delta",
            star_delta,
            &[
                ("-Q1", &["GEN.MPS-2.5-4A", "GEN.MPS-AUX-1NO1NC"]),
                ("-K1", &["GEN.CT-18A-24DC"]),
                ("-K2", &["GEN.CT-9A-24DC", "GEN.AUX-1NO1NC"]),
                ("-K3", &["GEN.CT-9A-24DC", "GEN.AUX-1NO1NC"]),
                ("-K4", &["GEN.TMR-24DC-OND-2"]),
                ("-X1", &["GEN.TB-2.5", "GEN.TB-PE-2.5"]),
                ("-M1", &["GEN.MOT-1.5KW-PTC"]),
                ("-S1", &["GEN.PB-RD-1NC"]),
                ("-S2", &["GEN.PB-GN-1NO"]),
            ],
        ),
        "SD",
    );
    lib.upsert_variant(drawn("Heater", "Enclosure heater", heater, &[("-F1", &["GEN.MCB-1P-B10"]), ("-E1", &["GEN.HEATER-100W"])]), "");
    lib
}

/// The macro `name` of a page that `draw` draws, with the parts of its devices.
fn drawn(name: &str, description: &str, draw: fn(&mut Pg), devices: &[(&str, &[&str])]) -> Macro {
    let mut prj = Project { pages: Default::default(), ..Default::default() };
    let page = add_page(&mut prj, "1", description, PageKind::Schematic);
    draw(&mut Pg { prj: &mut prj, page });
    assign_parts(&mut prj, &PartsDb::default(), devices);
    capture(&prj, page, None, name).expect("the page has items")
}

fn supply(g: &mut Pg) {
    for (y, name, key) in PHASES {
        g.sym(key, 20.0, y, 3, "", "", "");
        // N goes to -T1 alone: the page of the heater has its own, as it may be missing.
        if name != "N" {
            g.w(24.0, y, 400.0, y).sym("intr", 400.0, y, 3, "", name, "");
        }
    }
    g.sym("cb1", 60.0, 80.0, 0, "-F1", "", "").w(60.0, 24.0, 60.0, 76.0).w(60.0, 84.0, 60.0, 92.0);
    g.sym("psu", 60.0, 96.0, 0, "-T1", "", "24 V DC");
    g.path(&[(24.0, 48.0), (68.0, 48.0), (68.0, 92.0)]).w(76.0, 56.0, 76.0, 92.0);
    // +24V lower than 0V: the cross references of both are long with many pumps.
    g.w(60.0, 112.0, 60.0, 148.0).sym("intr", 60.0, 148.0, 0, "", "+24V", "");
    g.path(&[(68.0, 112.0), (68.0, 120.0), (100.0, 120.0), (100.0, 128.0)]).sym("intr", 100.0, 128.0, 0, "", "0V", "");
    g.text(180.0, 100.0, "Pages from a configuration", 3.5);
    g.text(180.0, 112.0, "The pages of this section are generated from the macro \"Pump station\":", 2.5);
    g.text(180.0, 119.0, "this supply, a page for each pump and one for an enclosure heater.", 2.5);
    g.text(180.0, 126.0, "Project data > Configurator: change the number of pumps, see the plan,", 2.5);
    g.text(180.0, 133.0, "generate. What you changed on a page by hand stays.", 2.5);
}

/// The phase `name` from the supply to x = `x` and down to y = `to`.
fn phase(g: &mut Pg, name: &str, x: f32, to: f32) {
    for (y, name, _) in PHASES.into_iter().filter(|(_, n, _)| *n == name) {
        g.sym("intr", 20.0, y, 1, "", name, "").path(&[(20.0, y), (x, y), (x, to)]);
    }
}

/// Motor protection, terminals 1 to 3 and PE; the motor wires leave the terminals at y = 168.
fn feeder(g: &mut Pg) {
    for (name, x, to) in [("L1", 60.0, 96.0), ("L2", 68.0, 96.0), ("L3", 76.0, 96.0), ("PE", 84.0, 160.0)] {
        phase(g, name, x, to);
    }
    g.sym("mps3", 60.0, 100.0, 0, "-Q1", "", "Pump {number}");
    g.sym("main3", 60.0, 136.0, 0, "-K1", "", "Pump {number}");
    for (i, x) in [60.0, 68.0, 76.0].into_iter().enumerate() {
        g.w(x, 104.0, x, 132.0).w(x, 140.0, x, 160.0).sym("term", x, 164.0, 0, "-X1", &(i + 1).to_string(), "").w(x, 168.0, x, 192.0);
    }
    g.sym("term_pe", 84.0, 164.0, 0, "-X1", "PE", "").w(84.0, 168.0, 84.0, 192.0);
}

/// The wires of the motor behind -Q1, all that is drawn so far but PE.
fn power_wires(g: &mut Pg) {
    for w in g.prj.pages[g.page].wires.iter_mut().filter(|w| w.a.y >= 104.0 && w.a.x != 84.0) {
        w.color = "BK".into();
        w.cross_section = "1.5 mm²".into();
    }
}

/// Stop, start and the self-holding contact of -K1 from x = `x`; what follows starts at y = 100.
fn start_stop(g: &mut Pg, x: f32) {
    // The cross reference of +24V above its name: the circuit drops from the rail.
    g.sym("intr", x - 20.0, 24.0, 1, "", "+24V", "").xref_at(0.0, -5.0).w(x - 20.0, 24.0, 400.0, 24.0);
    g.sym("intr", x - 20.0, 236.0, 1, "", "0V", "").w(x - 20.0, 236.0, 400.0, 236.0);
    g.sym("ol_nc", x, 40.0, 0, "-Q1", "", "").pins(&["21", "22"]).w(x, 24.0, x, 36.0);
    g.sym("pb_nc", x, 64.0, 0, "-S1", "", "Stop").w(x, 44.0, x, 60.0);
    g.sym("pb_no", x, 88.0, 0, "-S2", "", "Start").w(x, 68.0, x, 84.0).w(x, 92.0, x, 100.0);
    g.sym("no", x + 24.0, 88.0, 0, "-K1", "", "").pins(&["13", "14"]);
    g.path(&[(x, 76.0), (x + 24.0, 76.0), (x + 24.0, 84.0)]).path(&[(x + 24.0, 92.0), (x + 24.0, 100.0), (x, 100.0)]);
    g.sym("coil", x, 200.0, 0, "-K1", "", "Pump {number}").w(x, 100.0, x, 196.0).w(x, 204.0, x, 236.0);
}

fn direct(g: &mut Pg) {
    feeder(g);
    g.sym("motor3", 60.0, 196.0, 0, "-M1", "", "Pump {number}\n0.75 kW");
    power_wires(g);
    start_stop(g, 240.0);
}

fn star_delta(g: &mut Pg) {
    feeder(g);
    g.sym("motor3_6", 60.0, 196.0, 0, "-M1", "", "Pump {number}\n1.5 kW");
    // Delta contactor -K3 connects L1 L2 L3 to W2 U2 V2 through -X1:4 to 6, star contactor -K2 joins these.
    for (i, x) in [140.0, 148.0, 156.0].into_iter().enumerate() {
        let (from, y) = (60.0 + 8.0 * i as f32, 112.0 + 4.0 * i as f32);
        g.path(&[(from, y), (x, y), (x, 132.0)]).w(x, 140.0, x, 160.0);
        g.path(&[(x, y + 36.0), (x + 64.0, y + 36.0), (x + 64.0, 180.0)]);
        g.sym("term", x, 164.0, 0, "-X1", &(i + 4).to_string(), "");
    }
    g.sym("main3", 140.0, 136.0, 0, "-K3", "", "Delta");
    g.sym("main3", 204.0, 184.0, 0, "-K2", "", "Star");
    g.path(&[(204.0, 188.0), (204.0, 196.0), (212.0, 196.0)]).path(&[(220.0, 188.0), (220.0, 196.0), (212.0, 196.0)]).w(212.0, 188.0, 212.0, 196.0);
    g.path(&[(140.0, 168.0), (140.0, 228.0), (76.0, 228.0), (76.0, 216.0)]);
    g.path(&[(148.0, 168.0), (148.0, 232.0), (60.0, 232.0), (60.0, 216.0)]);
    g.path(&[(156.0, 168.0), (156.0, 224.0), (68.0, 224.0), (68.0, 216.0)]);
    power_wires(g);
    start_stop(g, 268.0);
    g.w(268.0, 100.0, 312.0, 100.0).w(312.0, 100.0, 346.0, 100.0).w(346.0, 100.0, 380.0, 100.0);
    g.sym("coil_on", 312.0, 200.0, 0, "-K4", "", "Star time").w(312.0, 100.0, 312.0, 196.0).w(312.0, 204.0, 312.0, 236.0);
    // Star until the time of -K4 has run, then delta, each locked against the other.
    for (x, timer, pins, lock, own, text) in [(346.0, "nc_on", ["25", "26"], "-K3", "-K2", "Star"), (380.0, "no_on", ["17", "18"], "-K2", "-K3", "Delta")] {
        g.sym(timer, x, 128.0, 0, "-K4", "", "").pins(&pins).w(x, 100.0, x, 124.0);
        g.sym("nc", x, 160.0, 0, lock, "", "").pins(&["61", "62"]).w(x, 132.0, x, 156.0);
        g.sym("coil", x, 200.0, 0, own, "", text).w(x, 164.0, x, 196.0).w(x, 204.0, x, 236.0);
    }
}

fn heater(g: &mut Pg) {
    phase(g, "L1", 60.0, 76.0);
    g.sym("pot_n", 20.0, 48.0, 3, "", "", "").w(24.0, 48.0, 100.0, 48.0);
    g.sym("cb1", 60.0, 80.0, 0, "-F1", "", "Heater").w(60.0, 84.0, 60.0, 116.0);
    g.sym("heater", 60.0, 120.0, 0, "-E1", "", "Enclosure heater\n100 W");
    g.path(&[(60.0, 124.0), (60.0, 140.0), (100.0, 140.0), (100.0, 48.0)]);
}
