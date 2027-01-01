use super::*;
use crate::simulation::{probe, Run};
use crate::testkit::Kit;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.01 * b.abs().max(0.01)
}

/// The coil -MB1 behind the switch -S1, between +24V and 0V.
fn coil(k: &mut Kit, x: f32, switch: &str, tag: &str) {
    let plus = k.sym("pot_24", x, 20.0, "", "");
    let minus = k.sym("pot_0v", x, 100.0, "", "");
    let s = k.sym("sel", x, 40.0, switch, "");
    let coil = k.sym("valve", x, 70.0, tag, "");
    k.wire((plus, ""), (s, "13"));
    k.wire((s, "14"), (coil, "A1"));
    k.wire((coil, "A2"), (minus, ""));
}

/// A source -GQ1, the 5/2 valve -QM1 with its coil -MB1 behind the switch -S1 and the
/// cylinder -MM1; `throttled`: with the flow control valve -RN1 at its rod side.
fn axis(throttled: bool) -> Kit {
    let mut k = Kit::new();
    coil(&mut k, 40.0, "-S1", "-MB1");
    let source = k.sym("fl_source", 204.0, 180.0, "-GQ1", "");
    let valve = k.sym("fl_valve52", 200.0, 140.0, "-QM1", "");
    let cylinder = k.sym("fl_cylinder", 200.0, 60.0, "-MM1", "");
    k.wire((source, "1"), (valve, "1"));
    k.wire((valve, "4"), (cylinder, "1"));
    if throttled {
        let rn = k.sym("fl_throttle", 260.0, 100.0, "-RN1", "");
        k.wire((valve, "2"), (rn, "2"));
        k.wire((rn, "1"), (cylinder, "2"));
    } else {
        k.wire((valve, "2"), (cylinder, "2"));
    }
    k.prj.fluid.links.insert("-QM1".into(), vec!["-MB1".into()]);
    k
}

fn run_of(k: &Kit) -> Run {
    Run::new(Circuit::build(&k.prj, &Netlist::build(&k.prj, true)))
}

fn switch(run: &mut Run, tag: &str, on: bool) {
    let d = run.circuit().find_device(tag).unwrap();
    assert!(run.operate(d, on));
}

/// The line at a port of a cylinder.
fn line(run: &Run, cylinder: usize, cap: bool) -> usize {
    let c = &run.circuit().fluid.cylinders[cylinder];
    if cap { c.cap.unwrap().line } else { c.rod.unwrap().line }
}

#[test]
fn a_cylinder_follows_its_valve_as_fast_as_it_can() {
    let k = axis(false);
    let mut run = run_of(&k);
    let plan = run.circuit().fluid.clone();
    assert_eq!((plan.sources.len(), plan.valves.len(), plan.cylinders.len(), plan.lines.len()), (1, 1, 1, 3));
    let c = &plan.cylinders[0];
    // Without data: a piston of 32 mm with a rod of 12 mm and a stroke of 100 mm.
    assert!(c.driven && c.motion == Some(0) && near(c.cap_area, 8.042) && near(c.rod_area, 6.911) && c.stroke == 0.1);
    let (cap, rod) = (line(&run, 0, true), line(&run, 0, false));
    // At rest 1 feeds 2: the rod side has the pressure, the piston is in.
    assert!(!run.valve(0) && near(run.fluid().pressure[rod], 6.0) && run.fluid().pressure[cap].abs() < 1e-6, "{:?}", run.fluid());
    assert_eq!((run.position(0), run.fluid().speed[0]), (0.0, 0.0));
    switch(&mut run, "-S1", true);
    let pickup = run.circuit().devices[run.circuit().find_device("-MB1").unwrap()].pickup;
    run.advance(pickup + 0.05);
    // Nothing throttles it: it moves as fast as a piston does, 1 m/s.
    assert!(run.valve(0) && run.fluid().speed[0] == 1.0 && near(run.position(0), 0.5), "{} {:?}", run.position(0), run.fluid());
    assert!(near(run.fluid().flow[cap], 6.0 * c.cap_area) && near(run.fluid().flow[rod], 6.0 * c.rod_area), "{:?}", run.fluid().flow);
    assert!(run.fluid().pressure[cap] < 6.0 && run.fluid().pressure[cap] > 4.0);
    run.advance(1.0);
    assert!(run.position(0) == 1.0 && run.fluid().speed[0] == 0.0 && near(run.fluid().pressure[cap], 6.0) && run.fluid().pressure[rod].abs() < 1e-6);
    assert!(run.fluid().flow.iter().all(|q| *q == 0.0), "{:?}", run.fluid().flow);
    switch(&mut run, "-S1", false);
    run.advance(1.0);
    assert!(!run.valve(0) && run.position(0) == 0.0);
}

#[test]
fn a_flow_control_valve_slows_the_side_it_throttles() {
    let mut k = axis(true);
    let mut run = run_of(&k);
    let c = run.circuit().fluid.cylinders[0].clone();
    let rod = line(&run, 0, false);
    switch(&mut run, "-S1", true);
    run.advance(0.3);
    // The air leaves the rod side through the needle: about 0.1 m/s, with more
    // pressure before the needle than the source has.
    let v = run.fluid().speed[0];
    assert!(v > 0.08 && v < 0.12, "{v}");
    assert!(run.fluid().chambers[0].1 > 6.0 && run.fluid().chambers[0].0 < 6.0, "{:?}", run.fluid().chambers);
    assert!(near(run.fluid().flow[rod], 6.0 * c.rod_area * v), "{:?}", run.fluid().flow);
    // The forces at the piston are even.
    assert!(near(c.force(run.fluid().chambers[0]), c.friction));
    let before = run.position(0);
    run.advance(0.2);
    assert!(near(run.position(0) - before, 0.2 * v / c.stroke), "{}", run.position(0));
    run.advance(2.0);
    assert_eq!(run.position(0), 1.0);
    // Back, the air passes the needle through its non-return valve.
    switch(&mut run, "-S1", false);
    run.advance(0.03);
    assert_eq!(run.fluid().speed[0], -1.0);
    run.advance(1.0);
    // Opened to twice its flow rate, the needle lets the piston move twice as fast.
    let assumed = run.circuit().assumptions.iter().find(|a| a.device == "-RN1" && a.what == Assumed::Flow).expect("the flow rate is assumed").value;
    assert!(near(assumed, 4.9), "{assumed}");
    k.prj.devices.entry("-RN1".into()).or_default().values.insert("device.flow_rate".into(), "9.8".into());
    let mut run = run_of(&k);
    assert!(!run.circuit().assumptions.iter().any(|a| a.what == Assumed::Flow));
    switch(&mut run, "-S1", true);
    run.advance(0.3);
    assert!(run.fluid().speed[0] > 1.9 * v && run.fluid().speed[0] < 2.1 * v, "{}", run.fluid().speed[0]);
}

#[test]
fn the_data_of_a_cylinder_and_the_pressure_of_the_project_count() {
    let mut k = axis(true);
    let assumed = |k: &Kit| -> Vec<(String, Assumed, f64)> { run_of(k).circuit().assumptions.iter().filter(|a| a.device.starts_with("-MM") || a.device.starts_with("-GQ")).map(|a| (a.device.clone(), a.what, a.value)).collect() };
    assert_eq!(assumed(&k), [("-GQ1".to_string(), Assumed::Pressure, 6.0), ("-MM1".to_string(), Assumed::Piston, 32.0), ("-MM1".to_string(), Assumed::Stroke, 100.0)]);
    k.prj.fluid.pressure = 8.0;
    let values = &mut k.prj.devices.entry("-MM1".into()).or_default().values;
    values.insert("device.piston_diameter".into(), "50".into());
    values.insert("device.rod_diameter".into(), "20".into());
    values.insert("device.stroke".into(), "250".into());
    assert_eq!(assumed(&k), []);
    let run = run_of(&k);
    let c = &run.circuit().fluid.cylinders[0];
    assert!(near(c.cap_area, 19.635) && near(c.rod_area, 16.493) && c.stroke == 0.25, "{c:?}");
    assert!(near(run.fluid().pressure[line(&run, 0, false)], 8.0));
    // The pressure set at the source itself comes first.
    k.prj.devices.entry("-GQ1".into()).or_default().values.insert("device.operating_pressure".into(), "5".into());
    let run = run_of(&k);
    assert!(near(run.fluid().pressure[line(&run, 0, false)], 5.0));
}

#[test]
fn a_single_acting_cylinder_returns_by_its_spring() {
    let mut k = Kit::new();
    coil(&mut k, 40.0, "-S1", "-MB1");
    let source = k.sym("fl_source", 204.0, 180.0, "-GQ1", "");
    let valve = k.sym("fl_valve32", 200.0, 140.0, "-QM1", "");
    let cylinder = k.sym("fl_cylinder_sa", 200.0, 60.0, "-MM1", "");
    k.wire((source, "1"), (valve, "1"));
    k.wire((valve, "2"), (cylinder, "1"));
    k.prj.fluid.links.insert("-QM1".into(), vec!["-MB1".into()]);
    let mut run = run_of(&k);
    let c = run.circuit().fluid.cylinders[0].clone();
    assert!(c.rod.is_none() && c.rod_area == 0.0 && c.spring > c.friction && c.driven);
    let cap = line(&run, 0, true);
    // At rest 2 is open to the atmosphere through 3, which nothing is connected to.
    assert!(run.fluid().pressure[cap].abs() < 1e-6 && run.position(0) == 0.0);
    switch(&mut run, "-S1", true);
    run.advance(1.0);
    assert!(run.position(0) == 1.0 && near(run.fluid().pressure[cap], 6.0));
    assert!(near(c.force(run.fluid().chambers[0]), 60.0 * c.cap_area - c.spring));
    switch(&mut run, "-S1", false);
    run.advance(0.05);
    assert!(run.fluid().speed[0] < 0.0 && run.position(0) < 1.0, "{:?}", run.fluid());
    run.advance(1.0);
    assert_eq!(run.position(0), 0.0);
}

#[test]
fn a_valve_with_two_coils_stays_where_the_last_one_has_put_it() {
    let mut k = axis(false);
    coil(&mut k, 100.0, "-S2", "-MB2");
    k.prj.fluid.links.insert("-QM1".into(), vec!["-MB1".into(), "-MB2".into()]);
    let mut run = run_of(&k);
    switch(&mut run, "-S1", true);
    run.advance(0.5);
    switch(&mut run, "-S1", false);
    run.advance(0.5);
    assert!(run.valve(0) && run.position(0) == 1.0, "it stays out");
    switch(&mut run, "-S2", true);
    run.advance(0.5);
    assert!(!run.valve(0) && run.position(0) == 0.0);
    // Both at once: it stays where it is.
    switch(&mut run, "-S1", true);
    run.advance(0.5);
    assert!(!run.valve(0));
}

#[test]
fn a_pressure_regulator_holds_the_pressure_it_is_set_to() {
    let mut k = Kit::new();
    let source = k.sym("fl_source", 200.0, 180.0, "-GQ1", "");
    let regulator = k.sym("fl_regulator", 200.0, 140.0, "-RP1", "");
    let gauge = k.sym("fl_gauge", 200.0, 100.0, "-BP1", "");
    k.wire((source, "1"), (regulator, "1"));
    let hose = k.wire((regulator, "2"), (gauge, "1"));
    let nl = Netlist::build(&k.prj, true);
    let run = Run::new(Circuit::build(&k.prj, &nl));
    assert!(near(probe::fluid(&run, &nl, gauge).unwrap().pressure.unwrap(), 6.0), "without a setting it is open");
    k.prj.devices.entry("-RP1".into()).or_default().values.insert("device.operating_pressure".into(), "4".into());
    let run = Run::new(Circuit::build(&k.prj, &nl));
    let r = probe::fluid(&run, &nl, gauge).unwrap();
    assert!(r.name == "-BP1" && near(r.pressure.unwrap(), 4.0) && r.flow.is_none(), "{r:?}");
    let r = probe::fluid(&run, &nl, hose).unwrap();
    assert!(near(r.pressure.unwrap(), 4.0) && r.flow == Some(0.0), "{r:?}");
    assert!(near(probe::fluid(&run, &nl, regulator).unwrap().pressure.unwrap(), 6.0), "the pressure before it");
    // Set above what the source has, it is open.
    k.prj.devices.entry("-RP1".into()).or_default().values.insert("device.operating_pressure".into(), "9".into());
    let run = Run::new(Circuit::build(&k.prj, &nl));
    assert!(near(probe::fluid(&run, &nl, gauge).unwrap().pressure.unwrap(), 6.0));
}

#[test]
fn a_pump_delivers_while_its_motor_runs() {
    let mut k = Kit::new();
    let (l, n) = (k.sym("pot_l1", 20.0, 20.0, "", ""), k.sym("pot_n", 60.0, 20.0, "", ""));
    let s1 = k.sym("sel", 20.0, 40.0, "-S1", "");
    let m1 = k.sym("motor1", 20.0, 80.0, "-M1", "");
    k.wire((l, ""), (s1, "13"));
    k.wire((s1, "14"), (m1, "L"));
    k.wire((m1, "N"), (n, ""));
    coil(&mut k, 100.0, "-S2", "-MB1");
    k.prj.fluid.medium = Medium::HydraulicOil;
    let pump = k.sym("fl_pump", 204.0, 200.0, "-GP1", "");
    let tank = k.sym("fl_tank", 260.0, 200.0, "-CM1", "");
    let valve = k.sym("fl_valve42", 200.0, 140.0, "-QM1", "");
    let cylinder = k.sym("fl_cylinder", 200.0, 60.0, "-MM1", "");
    k.wire((pump, "P"), (valve, "P"));
    k.wire((valve, "T"), (tank, "1"));
    k.wire((valve, "A"), (cylinder, "1"));
    k.wire((valve, "B"), (cylinder, "2"));
    k.prj.fluid.links.insert("-QM1".into(), vec!["-MB1".into()]);
    k.prj.fluid.links.insert("-GP1".into(), vec!["-M1".into()]);
    let mut run = run_of(&k);
    let c = run.circuit().fluid.cylinders[0].clone();
    // Oil: 160 bar, a piston of 50 mm, a stroke of 200 mm, at most 0.5 m/s.
    assert!(near(c.cap_area, 19.635) && c.stroke == 0.2 && c.limit == 0.5 && c.driven, "{c:?}");
    assert!(run.fluid().pressure.iter().all(|p| p.abs() < 1e-6), "the pump stands: {:?}", run.fluid().pressure);
    assert_eq!(run.position(0), 0.0);
    // At rest the valve feeds A: with the pump the piston goes out.
    switch(&mut run, "-S1", true);
    run.advance(0.2);
    assert!(run.fluid().speed[0] == 0.5 && near(run.position(0), 0.5), "{} {:?}", run.position(0), run.fluid());
    run.advance(1.0);
    assert!(run.position(0) == 1.0 && near(run.fluid().pressure[line(&run, 0, true)], 160.0));
    switch(&mut run, "-S2", true);
    run.advance(1.0);
    assert!(run.position(0) == 0.0 && near(run.fluid().pressure[line(&run, 0, false)], 160.0) && run.fluid().pressure[line(&run, 0, true)].abs() < 1e-6);
    // Without the pump nothing holds the pressure.
    switch(&mut run, "-S1", false);
    assert!(run.fluid().pressure.iter().all(|p| p.abs() < 1e-6));
}

#[test]
fn a_cylinder_no_source_reaches_follows_its_coil_in_its_time() {
    let mut k = axis(false);
    k.prj.pages[0].symbols.retain(|s| s.tag != "-GQ1");
    let mut run = run_of(&k);
    let c = run.circuit().fluid.cylinders[0].clone();
    assert!(!c.driven && c.motion == Some(0));
    switch(&mut run, "-S1", true);
    run.advance(0.5);
    // A second for its stroke; for the pressures it stands.
    assert!(run.direction(0) == 1 && near(run.position(0), 0.5 - run.circuit().devices[run.circuit().find_device("-MB1").unwrap()].pickup), "{}", run.position(0));
    assert!(run.fluid().speed[0] == 0.0 && run.fluid().pressure.iter().all(|p| p.abs() < 1e-6), "{:?}", run.fluid());
    run.advance(1.0);
    assert_eq!(run.position(0), 1.0);
}

#[test]
fn the_press_has_its_pressures_and_flows() {
    let prj = crate::sample::example("pneumatic_press").unwrap();
    let nl = Netlist::build(&prj, true);
    let mut run = Run::new(Circuit::build(&prj, &nl));
    let plan = run.circuit().fluid.clone();
    assert_eq!((plan.sources.len(), plan.valves.len(), plan.cylinders.len(), plan.passages.len()), (1, 2, 2, 9));
    assert!(plan.valves.iter().all(|v| v.coils.len() == 1) && plan.cylinders.iter().all(|c| c.driven));
    let id = |tag: &str| prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.tag.ends_with(tag) && plan.spot(s.id).is_some()).unwrap().id;
    let reading = |run: &Run, tag: &str| probe::fluid(run, &nl, id(tag)).unwrap();
    // At rest: 6 bar up to the rod sides, the pistons are in.
    assert!(near(reading(&run, "-BP1").pressure.unwrap(), 6.0) && near(reading(&run, "-GQ1").pressure.unwrap(), 6.0));
    let r = reading(&run, "-MM1");
    assert!(r.name.ends_with("-MM1") && near(r.pressure.unwrap(), 6.0) && r.velocity == Some(0.0) && r.position == Some(0.0) && r.flow == Some(0.0), "{r:?}");
    assert_eq!(reading(&run, "-QM1").actuated, Some(false));
    switch(&mut run, "-S2", true);
    run.advance(0.3);
    // The clamp goes out against its flow control valve in about a second.
    let r = reading(&run, "-MM1");
    let v = r.velocity.unwrap();
    assert!(v > 0.09 && v < 0.11 && near(r.flow.unwrap(), 6.0 * plan.cylinders[0].cap_area * v) && r.position.unwrap() > 10.0, "{r:?}");
    assert_eq!(reading(&run, "-QM1").actuated, Some(true));
    assert!(near(reading(&run, "-GQ1").flow.unwrap(), r.flow.unwrap()), "what the cylinder takes comes from the source");
    let supply = reading(&run, "-BP1").pressure.unwrap();
    assert!(supply < 6.0 && supply > 5.8, "{supply}");
    // The hoses read their pressure and their flow.
    let hose = prj.pages.iter().flat_map(|p| &p.wires).find(|w| nl.wire_net.get(&w.id).and_then(|n| plan.line(*n)) == Some(plan.sources[0].port.line)).unwrap().id;
    let r = probe::at(&run, &nl, &[], hose).unwrap();
    assert!(r.name.starts_with('H') && near(r.pressure.unwrap(), 6.0) && near(r.flow.unwrap(), 6.0 * plan.cylinders[0].cap_area * v) && r.voltage.is_none(), "{r:?}");
    assert_eq!(probe::signal(&run, &nl, hose), Some(crate::simulation::trace::Signal::Pressure(plan.sources[0].port.line)));
}

#[test]
fn hoses_let_more_through_the_wider_and_the_shorter_they_are() {
    assert_eq!((inner_diameter("8 mm"), inner_diameter("DN 25"), inner_diameter("DN25"), inner_diameter("")), (5.6, 25.0, 25.0, 6.0));
    assert!(near(inner_diameter("1/4\""), 4.445) && near(inner_diameter("12x1,5"), 8.4));
    // A metre of 8 mm hose with air of 6 bar: about 370 l/min for every bar.
    let g = hose(1.0, 5.6, density(Medium::CompressedAir, 6.0));
    assert!(g > 300.0 && g < 400.0, "{g}");
    assert!(near(hose(4.0, 5.6, 8.4), g / 2.0) && hose(1.0, 8.0, 8.4) > 2.0 * g);
    assert!(hose(1.0, 5.6, density(Medium::HydraulicOil, 160.0)) < g / 5.0);
    assert!(near(series(&[2.0, 2.0]), 1.0) && near(series(&[1.0, 1e9]), 1.0));
}

#[test]
fn a_fitting_passes_the_pressure_to_all_its_arms() {
    let mut k = axis(false);
    // The source feeds the valve over a T fitting, with a gauge at the third arm.
    let source = k.sym("fl_source", 300.0, 180.0, "-GQ2", "");
    let tee = k.sym("fl_tee", 300.0, 140.0, "-XM1", "");
    let elbow = k.sym("fl_elbow", 340.0, 140.0, "-XM2", "");
    let cylinder = k.sym("fl_cylinder_sa", 300.0, 60.0, "-MM2", "");
    k.wire((source, "1"), (tee, "2"));
    k.wire((tee, "1"), (cylinder, "1"));
    k.wire((tee, "3"), (elbow, "1"));
    let run = run_of(&k);
    let plan = &run.circuit().fluid;
    let c = plan.cylinders.iter().position(|c| c.tag == "-MM2").unwrap();
    assert!(plan.cylinders[c].driven, "a source reaches it through the fitting");
    assert_eq!(plan.passages.len(), 2, "two arms pass to the first, the elbow has one line only");
    assert!(near(run.fluid().pressure[line(&run, c, true)], 6.0), "{:?}", run.fluid());
}
