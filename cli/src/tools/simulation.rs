//! Simulation tools that keep a running simulation in the session: started from the
//! open project with the first steps, stepped on with the steps of the scenarios,
//! read and stopped. The MCP server keeps it for the connection; one call of the
//! command line plays a whole sequence with the command `simulate`.

use super::{optional, Args, Kind, Tool};
use crate::session::Session;
use openecraft_api::builtin::simulation::{circuit, state_json, steps_json, STEPS};
use openecraft_api::DeviceModel;
use openecraft_core::simulation::plc::PlcError;
use openecraft_core::simulation::scenario;
use openecraft_core::simulation::Run;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "simulation_step",
        help: tr_const!("Plays steps on the simulation of the open project and returns what they found and the state after them. The first call starts the simulation at rest, every further one goes on where the last one ended; changes of the project show when it starts anew"),
        params: &[optional("steps", Kind::Str, STEPS), optional("restart", Kind::Bool, tr_const!("Start anew at rest before the steps"))],
        needs_project: true,
        run: step,
    },
    Tool {
        name: "get_simulation_state",
        help: tr_const!("The state of the running simulation: devices with voltage, current and power, potentials and the changes of state so far"),
        params: &[optional("device", Kind::Str, tr_const!("Only this device"))],
        needs_project: true,
        run: state,
    },
    Tool { name: "stop_simulation", help: tr_const!("Ends the running simulation"), params: &[], needs_project: false, run: stop },
];

fn running(s: &mut Session) -> Result<&mut Run, String> {
    s.simulation.as_mut().ok_or_else(|| tr("No simulation is running: simulation_step starts one").to_string())
}

fn step(s: &mut Session, a: &Args) -> Result<Value, String> {
    let steps = scenario::parse(a.str("steps").unwrap_or_default())?;
    if a.flag("restart") || s.simulation.is_none() {
        let models: Vec<DeviceModel> = s.plugins.device_models().cloned().collect();
        s.simulation = Some(Run::new(circuit(s.project()?, &models)));
    }
    let run = running(s)?;
    let played = scenario::play_more(run, &steps, &mut |_| Err(PlcError::new(tr("No PLC is linked to the simulation"))), &mut |_| {});
    if let Some(message) = scenario::ended(&steps, &played) {
        return Err(message);
    }
    Ok(json!({ "passed": played.iter().all(|p| p.failure.is_none()), "steps": steps_json(&steps, &played), "state": state_json(run) }))
}

fn state(s: &mut Session, a: &Args) -> Result<Value, String> {
    let run = running(s)?;
    let all = state_json(run);
    let Some(name) = a.str("device") else { return Ok(all) };
    let device = run.circuit().find_device(name).ok_or_else(|| tr_fmt!("{} is not a device of the circuit", name))?;
    let tag = run.circuit().devices[device].tag.as_str();
    Ok(all["devices"].as_array().and_then(|list| list.iter().find(|d| d["tag"] == tag).cloned()).unwrap_or(Value::Null))
}

fn stop(s: &mut Session, _: &Args) -> Result<Value, String> {
    Ok(json!({ "stopped": s.simulation.take().is_some() }))
}

#[cfg(test)]
mod tests;
