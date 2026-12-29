use super::*;
use crate::testing::*;

fn relay() -> Session {
    let mut s = session();
    run(&mut s, "new_project", json!({ "example": "self_holding_relay" })).unwrap();
    s
}

fn device(state: &Value, tag: &str) -> Value {
    state["devices"].as_array().unwrap().iter().find(|d| d["tag"].as_str().unwrap().ends_with(tag)).unwrap().clone()
}

#[test]
fn a_simulation_is_started_stepped_read_and_stopped() {
    let mut s = relay();
    assert!(run(&mut s, "get_simulation_state", json!({})).unwrap_err().contains("simulation_step"));
    // Without steps the simulation starts and shows the circuit at rest.
    let rest = run(&mut s, "simulation_step", json!({})).unwrap();
    assert_eq!((rest["passed"].clone(), rest["state"]["time"].clone()), (json!(true), json!(0.0)));
    assert_eq!(device(&rest["state"], "-K1")["on"], false);
    let v = run(&mut s, "simulation_step", json!({ "steps": "press -S2; wait 0.2; release -S2; wait 0.3; expect -K1 on" })).unwrap();
    assert_eq!(v["passed"], true);
    assert_eq!(v["state"]["time"], 0.5);
    // The simulation goes on where the steps before left it.
    let v = run(&mut s, "simulation_step", json!({ "steps": "wait 1; expect -K1 off" })).unwrap();
    assert_eq!((v["passed"].clone(), v["state"]["time"].clone()), (json!(false), json!(1.5)));
    let k1 = run(&mut s, "get_simulation_state", json!({ "device": "-K1" })).unwrap();
    assert_eq!(k1["on"], true);
    assert!(k1["current"].as_f64().unwrap() > 0.0);
    assert!(run(&mut s, "get_simulation_state", json!({ "device": "-X9" })).is_err());
    // Anew at rest.
    let v = run(&mut s, "simulation_step", json!({ "restart": true, "steps": "wait 0.1; expect -K1 off" })).unwrap();
    assert_eq!((v["passed"].clone(), v["state"]["time"].clone()), (json!(true), json!(0.1)));
    assert_eq!(run(&mut s, "stop_simulation", json!({})).unwrap()["stopped"], true);
    assert_eq!(run(&mut s, "stop_simulation", json!({})).unwrap()["stopped"], false);
    assert!(run(&mut s, "get_simulation_state", json!({})).is_err());
}

#[test]
fn another_project_ends_the_simulation() {
    let mut s = relay();
    run(&mut s, "simulation_step", json!({ "steps": "press -S2" })).unwrap();
    run(&mut s, "new_project", json!({ "discard": true })).unwrap();
    assert!(run(&mut s, "get_simulation_state", json!({})).is_err());
}

#[test]
fn a_step_that_waits_without_end_is_refused() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    for bad in ["wait 1e39", "wait 3.3e38"] {
        assert!(run(&mut s, "simulation_step", json!({ "steps": bad })).unwrap_err().contains(&format!("With the step {bad} ")));
    }
    // Every call may take the longest time anew.
    for _ in 0..2 {
        assert_eq!(run(&mut s, "simulation_step", json!({ "steps": "wait 3600" })).unwrap()["passed"], true);
    }
    assert_eq!(run(&mut s, "get_simulation_state", json!({})).unwrap()["time"], 7200.0);
}
