use super::*;
use crate::model::simulation::Fault;
use crate::netlist::Netlist;

fn circuit() -> Circuit {
    let prj = crate::sample::example("self_holding_relay").unwrap();
    Circuit::build(&prj, &Netlist::build(&prj, true))
}

#[test]
fn steps_are_read_and_written() {
    let text = "press -S2; wait 200ms\nRelease -S2\n# a comment\nwait 0,5 s; expect -K1 on; expect -P1 works; expect -P2 idle; expect -K1 voltage > 20; expect -P1 current <= 1; set -F1 off";
    let steps = parse(text).unwrap();
    assert_eq!(steps[1], Step::Wait(0.2));
    assert_eq!(steps[2], Step::Set { device: "-S2".into(), on: false });
    let written = "set -S2 on\nwait 0.2\nset -S2 off\nwait 0.5\nexpect -K1 on\nexpect -P1 works\nexpect -P2 idle\nexpect -K1 voltage > 20\nexpect -P1 current < 1\nset -F1 off";
    assert_eq!(format(&steps), written);
    assert_eq!(parse(written).unwrap(), steps);
    assert!(parse(" \n# nothing\n;").unwrap().is_empty());
    for bad in ["wait nan", "jump -S1", "set -S1 maybe", "wait long", "wait -1", "expect -K1", "expect -K1 current = 2", "expect -K1 speed > 2", "press"] {
        let e = parse(bad).unwrap_err();
        assert!(e.contains(bad), "{e}");
    }
}

#[test]
fn numbers_are_rounded_to_three_digits() {
    let texts: Vec<String> = [24.0, 0.125, 1.5, 230.4, 12.34, 0.0, 0.00049].into_iter().map(rounded).collect();
    assert_eq!(texts, ["24", "0.125", "1.5", "230", "12.3", "0", "0"]);
}

#[test]
fn a_scenario_plays_on_the_circuit_and_says_what_it_did_not_expect() {
    let steps = parse("press -S2; wait 0.2; release -S2; wait 0.5; expect -K1 on; expect -P1 works; expect -P2 works; expect -K1 voltage > 1000; press -K1; press -X9; expect -K1 current < 100").unwrap();
    let outcome = play(circuit(), &steps);
    let failures: Vec<Option<Failure>> = outcome.steps.iter().map(|s| s.failure).collect();
    assert_eq!(failures[..6], [None; 6]);
    assert_eq!(failures[6], Some(Failure::State));
    assert!(matches!(failures[7], Some(Failure::Value(v)) if v > 1.0));
    assert_eq!(failures[8], Some(Failure::Fixed));
    assert_eq!(failures[9], Some(Failure::Unknown));
    assert_eq!(failures[10], None);
    assert!(!outcome.passed());
    assert!((outcome.steps[4].time - 0.7).abs() < 1e-9);
    assert!(outcome.run.is_on(outcome.run.circuit().find_device("-K1").unwrap()));
    let text = |i: usize| failure_issue("Start", i + 1, &steps[i], failures[i].unwrap(), None).message();
    assert_eq!(text(6), "Simulation Start, step 7: -P2 does not work, expected to work");
    assert!(text(7).starts_with("Simulation Start, step 8: the voltage of -K1 is ") && text(7).ends_with(" V, expected more than 1000 V"), "{}", text(7));
    assert_eq!(text(8), "Simulation Start, step 9: -K1 cannot be operated by hand");
    assert_eq!(text(9), "Simulation Start, step 10: -X9 is not a device of the circuit");
}

#[test]
fn a_device_is_found_by_the_end_of_its_tag_if_only_one_ends_so() {
    let c = circuit();
    let k1 = c.find_device("-K1").unwrap();
    assert!(c.devices[k1].tag.ends_with("-K1"));
    assert_eq!(c.find_device(&c.devices[k1].tag), Some(k1));
    assert_eq!(c.find_device("1"), None, "several tags end with 1");
    assert_eq!(c.find_device(""), None);
}

#[test]
fn faults_are_put_in_and_repaired_by_steps_and_motors_are_expected_to_turn() {
    let text = "fault -P2 short\nwait 0.1\nexpect -F1 off\nrepair -P2\nfault -K1 open\nfault -P1 earth\nexpect -M1 forward\nexpect -M1 reverse";
    let steps = parse(&text.replace('\n', "; ")).unwrap();
    assert_eq!(steps[0], Step::Fault { device: "-P2".into(), fault: Some(Fault::Short) });
    assert_eq!(steps[3], Step::Fault { device: "-P2".into(), fault: None });
    assert_eq!(steps[6], Step::Expect { device: "-M1".into(), state: Expected::Forward });
    assert_eq!(format(&steps), text);
    assert_eq!(device_of(&steps[3]), Some("-P2"));
    for bad in ["fault -P2 burnt", "fault -P2", "repair"] {
        assert!(parse(bad).is_err(), "{bad}");
    }
    // The relay is shorted: the breaker of the control voltage trips.
    let steps = parse("expect -F1 on; fault -K1 short; wait 0.1; expect -F1 off; repair -K1; set -F1 on; wait 0.1; expect -F1 on; expect -P2 works; fault -X9 open; expect -P2 forward").unwrap();
    let outcome = play(circuit(), &steps);
    let failures: Vec<Option<Failure>> = outcome.steps.iter().map(|s| s.failure).collect();
    assert_eq!(failures[..9], [None; 9], "{failures:?}");
    assert_eq!(failures[9], Some(Failure::Unknown));
    assert_eq!(failures[10], Some(Failure::State), "a lamp does not turn");
}

#[test]
fn the_motor_of_the_conveyor_is_expected_to_turn_forward() {
    let prj = crate::sample::demo_project();
    let circuit = Circuit::build(&prj, &Netlist::build(&prj, true));
    let steps = parse("expect -M1 forward; press -S3; wait 0.2; release -S3; wait 0.5; expect -M1 forward; expect -M1 reverse").unwrap();
    let outcome = play(circuit, &steps);
    let failures: Vec<Option<Failure>> = outcome.steps.iter().map(|s| s.failure).collect();
    assert_eq!(failures, [Some(Failure::State), None, None, None, None, None, Some(Failure::State)]);
    let issue = failure_issue("Start", 7, &steps[6], Failure::State, None);
    assert!(issue.message().contains("-M1 does not turn in reverse"), "{}", issue.message());
}

#[test]
fn motions_are_put_and_expected_by_their_names() {
    let prj = crate::sample::example("pneumatic_press").unwrap();
    let c = Circuit::build(&prj, &Netlist::build(&prj, true));
    let text = "expect -MM1 off; set -S2 on; wait 0.3; expect -MM1 forward; expect -MM1 > 10; expect -MM1 < 50; wait 1.5; expect -MM1 on; expect -BG1 on; \
                set -MM1 40; expect -MM1 = 40; expect -BG1 off; set -MM2 on; expect -MM2 on; expect -MM2 reverse; set -MM2 off; expect -MM2 off; \
                expect -MM1 off; expect -MM9 on; set -MM9 50";
    let steps = parse(text).unwrap();
    let outcome = play(c, &steps);
    let failures: Vec<Option<Failure>> = outcome.steps.iter().map(|s| s.failure).collect();
    assert_eq!(failures[..17], [None; 17], "{failures:?}");
    assert_eq!(failures[17..], [Some(Failure::State), Some(Failure::Unknown), Some(Failure::Unknown)]);
}

/// The demo, whose PLC has a program: every wait runs its cycles.
fn conveyor(program: Option<&str>) -> Circuit {
    let mut prj = crate::sample::demo_project();
    if let Some(program) = program {
        prj.simulation.program = program.into();
    }
    Circuit::build(&prj, &Netlist::build(&prj, true))
}

#[test]
fn a_step_beyond_the_time_or_the_numbers_of_the_simulation_is_refused_by_name() {
    for bad in ["wait 1e39", "wait 3.3e38", "wait 1e400", "wait 3601", "wait 3600001 ms", "wait inf"] {
        let e = parse(&format!("press -S2; {bad}; expect -K1 on")).unwrap_err();
        assert!(e.contains(&format!("the step {bad} the simulated time is longer than the 3600 s")), "{e}");
    }
    // All waits count together.
    assert!(parse("wait 3600").is_ok() && parse(&vec!["wait 0.1"; 36_000].join(";")).is_ok());
    assert!(parse("wait 3000; wait 600; wait 0.5").unwrap_err().contains("the step wait 0.5 "));
    for bad in ["set Level 1e39", "set Level -1e400", "expect Level > 1e39", "expect -K1 voltage < 1e39"] {
        let e = parse(bad).unwrap_err();
        assert!(e.contains("too large") && e.ends_with(bad), "{e}");
    }
    assert!(parse("set Level 3.3e38").is_ok());
}

#[test]
fn a_stored_wait_without_end_ends_the_scenario_at_once() {
    // A project may hold what the text of the steps no longer takes.
    for seconds in [1e39, f64::INFINITY, f64::NAN, MAX_TIME + 1.0] {
        let steps = [Step::Wait(1.0), Step::Wait(seconds), Step::Free("Start".into())];
        let outcome = play(conveyor(None), &steps);
        // Not a number is no time.
        if seconds.is_nan() {
            assert_eq!(outcome.steps.len(), 3);
            continue;
        }
        assert_eq!(outcome.steps.len(), 2, "the steps after it are not played");
        assert!((outcome.steps[1].time - 1.0).abs() < 1e-9 && outcome.steps[1].failure == Some(Failure::TooLong), "{:?}", outcome.steps);
        assert!(!outcome.passed());
    }
    let steps = [Step::Wait(1.0), Step::Wait(1e39)];
    let played = play(conveyor(None), &steps).steps;
    assert_eq!(ended(&steps, &played).unwrap(), "With the step wait 1e39 the simulated time is longer than the 3600 s one call or scenario may take");
    let issue = failure_issue("Start", 2, &steps[1], Failure::TooLong, None);
    assert_eq!(issue.message(), "Simulation Start, step 2: wait 1e39 goes beyond the 3600 s a scenario may take; the steps from here on are not played");
    assert_eq!(ended(&steps, &played[..1]), None);
}

#[test]
fn a_program_that_computes_too_much_ends_the_scenario_and_the_simulation_goes_on_after_it() {
    let program = "VAR\n    i : INT;\nEND_VAR\nFOR i := 1 TO 30000 DO\n    Valve := NOT Valve;\nEND_FOR;";
    let mut run = Run::new(conveyor(Some(program)));
    let steps = [Step::Wait(MAX_TIME), Step::Wait(0.1)];
    let more = |run: &mut Run, steps: &[Step]| play_within(run, steps, 5_000_000, &mut |_| unreachable!("no PLC outside"), &mut |_| {});
    let played = more(&mut run, &steps);
    assert_eq!((played.len(), played[0].failure), (1, Some(Failure::TooMuch)));
    assert!(played[0].time > 0.1 && played[0].time < MAX_TIME, "{played:?}");
    assert!(ended(&steps, &played).unwrap().contains("in the step wait 3600: "));
    assert!(failure_issue("Start", 1, &steps[0], Failure::TooMuch, None).message().starts_with("Simulation Start, step 1: stopped within wait 3600, "));
    // The next call has its own limit.
    let time = run.time();
    let played = more(&mut run, &steps[1..]);
    assert!((played[0].time - time - 0.1).abs() < 1e-9 && played[0].failure.is_none(), "{played:?}");
}

#[test]
fn an_hour_with_the_cycles_of_a_plc_is_played() {
    let steps = parse("wait 3600; expect Valve off").unwrap();
    let outcome = play(conveyor(None), &steps);
    assert!(outcome.passed() && outcome.run.plc().scans() > 350_000);
}

#[test]
fn very_large_numbers_are_written_with_their_power_of_ten() {
    assert_eq!(step_text(&Step::Wait(1e39)), "wait 1e39");
    assert_eq!(step_text(&Step::Value { variable: "Level".into(), value: 1e20 }), "set Level 1e20");
    assert_eq!(parse("set Level 1e20").unwrap(), [Step::Value { variable: "Level".into(), value: 1e20 }]);
}
