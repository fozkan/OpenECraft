//! Runs stored scripts (roadmap 2.44): their check before they are kept and before they run, and the steps, each a
//! command of the plugins run in one [`DynamicBatch`]. A script is data: it calls commands with literals and expressions
//! of the format language over its parameters and the answers of earlier steps, nothing else.

use crate::builtin::languages::{asks_translator, MACHINE_TRANSLATE};
use crate::params::{self, Param};
use crate::{coded, is_snake_case, kind_of, DynamicBatch, ErrorKind, Plugins};
use openecraft_core::format_lang::{self, Expr, Kind, Options, Resolve, ResolveError, Seg};
use openecraft_core::model::scripts::{Script, Step, EXPRESSION};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{Map, Value};

/// The most commands one run of a script calls.
pub const MAX_RUNS: usize = 10_000;

/// The most elements the `for_each` of one run go through, with those a condition leaves out.
pub const MAX_ELEMENTS: usize = 100_000;

/// The most the answers one run keeps may take, about their bytes as JSON.
pub const MAX_KEPT: usize = 32_000_000;

/// The longest name of a script: the name of its command is a tool name, which AI services limit to 64 characters.
pub const MAX_NAME: usize = 57;

/// Commands no script calls: a translation may ask a service, and a script changes no scripts.
const REFUSED: [&str; 3] = [MACHINE_TRANSLATE, "define_script", "delete_script"];

/// The command that can run a PLC outside the simulation (its parameter `plc`).
const SIMULATE: &str = "simulate";

/// Whether `command` is kept from a caller nobody watches: a stored script and an event handler.
pub(crate) fn refused(plugins: &Plugins, command: &str, args: &Map<String, Value>) -> bool {
    REFUSED.contains(&command) || asks_translator(command, args) || outside_plc(plugins, command, args).is_some()
}

/// The PLC outside the simulation that `command` would run.
fn outside_plc<'a>(plugins: &Plugins, command: &str, args: &'a Map<String, Value>) -> Option<&'a str> {
    args.get("plc").and_then(Value::as_str).filter(|n| command == SIMULATE && plugins.plc_backend(n).is_some_and(|b| b.is_link()))
}

/// The expression an argument is (`{"=": "…"}`).
fn expression(v: &Value) -> Option<&str> {
    v.as_object().filter(|o| o.len() == 1)?.get(EXPRESSION)?.as_str()
}

/// The expressions in an argument, at any depth.
fn expressions<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
    match (expression(v), v) {
        (Some(e), _) => out.push(e),
        (None, Value::Array(l)) => l.iter().for_each(|v| expressions(v, out)),
        (None, Value::Object(o)) => o.values().for_each(|v| expressions(v, out)),
        _ => {}
    }
}

fn parse(text: &str) -> Result<Expr, String> {
    format_lang::parse(text).map_err(|e| tr_fmt!("Invalid expression {}: {}", text, e))
}

/// The path of a `for_each`: only a path can lead to a list of objects.
fn list_path(text: &str) -> Result<Expr, String> {
    let expr = parse(text)?;
    match expr.kind {
        Kind::Path(_) => Ok(expr),
        _ => Err(tr_fmt!("for_each must name a list of a parameter or an earlier result, not calculate one: {}", text)),
    }
}

/// Whether `script` can run: its names, and for every step that the command exists, that its literals fit the parameters
/// and that its expressions read and name only what is known there. `find` gives the parameters of a command.
pub fn validate(script: &Script, find: &dyn Fn(&str) -> Option<Vec<Param>>) -> Result<(), String> {
    if !is_snake_case(&script.name) || script.name.len() > MAX_NAME {
        return Err(tr_fmt!("The name of a script must be snake_case with at most {} characters: {}", MAX_NAME, script.name));
    }
    if script.steps.is_empty() {
        return Err(tr_fmt!("The script {} has no steps", script.name));
    }
    let mut known: Vec<&str> = Vec::new();
    let name = |name: &str, known: &[&str]| if is_snake_case(name) && !known.contains(&name) { Ok(()) } else { Err(tr_fmt!("The name '{}' in the script is invalid or already taken", name)) };
    for p in &script.params {
        name(&p.name, &known)?;
        // The default is an argument like any other.
        let default = p.default.iter().map(|v| (p.name.to_string(), v.clone())).collect();
        params::check(&[Param { required: false, ..p.clone() }], &default)?;
        known.push(&p.name);
    }
    for (i, step) in script.steps.iter().enumerate() {
        let of_step = |e: String| coded(kind_of(&e), tr_fmt!("Step {} of the script ({}): {}", i, step.command, e));
        let params = find(&step.command).filter(|_| !REFUSED.contains(&step.command.as_str()) && !asks_translator(&step.command, &step.args)).ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("Step {} of the script: a script cannot call the command {}", i, step.command)))?;
        if !step.for_each.is_empty() {
            uses(&list_path(&step.for_each).map_err(of_step)?, &known).map_err(of_step)?;
            name(step.element(), &known).map_err(of_step)?;
        }
        let mut here = known.clone();
        here.extend((!step.for_each.is_empty()).then(|| step.element()));
        check_args(step, params, &here).map_err(of_step)?;
        if !step.condition.is_empty() {
            uses(&parse(&step.condition).map_err(of_step)?, &here).map_err(of_step)?;
        }
        if !step.result.is_empty() {
            name(&step.result, &here).map_err(of_step)?;
            known.push(&step.result);
        }
    }
    check_trigger(script)
}

/// What the parameter `p` of a script that runs after a change gets from the event: by its name the ids of the `pages`,
/// the `enclosures`, the objects `created`, `changed`, `moved` or `deleted` or all `objects` of them, the names of the
/// `areas`, or whether `everything` may have changed. `None` for a parameter the event does not fill.
fn from_event(p: &Param, event: &crate::ProjectEvent) -> Option<Value> {
    let of = |change: &str| event.objects.get(change).into_iter().flat_map(|kinds| kinds.values().flatten().copied()).collect::<Vec<u64>>();
    match (&*p.name, p.kind) {
        ("pages", params::Kind::Ids | params::Kind::List) => Some(event.pages.clone().into()),
        ("enclosures", params::Kind::Ids | params::Kind::List) => Some(event.enclosures.clone().into()),
        ("objects", params::Kind::Ids | params::Kind::List) => Some(CHANGES.iter().flat_map(|c| of(c)).collect::<Vec<u64>>().into()),
        (change, params::Kind::Ids | params::Kind::List) if CHANGES.contains(&change) => Some(of(change).into()),
        ("areas", params::Kind::List) => Some(event.areas.clone().into()),
        ("everything", params::Kind::Bool) => Some(event.everything.into()),
        _ => None,
    }
}

const CHANGES: [&str; 4] = ["created", "changed", "moved", "deleted"];

/// The arguments of `script` when it runs after `event`.
pub(crate) fn event_args(script: &Script, event: &crate::ProjectEvent) -> Map<String, Value> {
    script.params.iter().filter_map(|p| Some((p.name.to_string(), from_event(p, event)?))).collect()
}

fn check_trigger(script: &Script) -> Result<(), String> {
    let Some(on) = &script.on else { return Ok(()) };
    let unknown = on.kinds.iter().find(|k| !CHANGES.contains(&k.as_str())).or_else(|| on.objects.iter().find(|k| !openecraft_core::changes::OBJECT_KINDS.contains(&k.as_str())));
    if let Some(name) = unknown {
        return Err(tr_fmt!("The script {} runs after an unknown kind of change or object: {}", script.name, name));
    }
    match script.params.iter().find(|p| p.required && p.default.is_none() && from_event(p, &Default::default()).is_none()) {
        Some(p) => Err(tr_fmt!("The script {} runs after changes: its parameter {} needs a default", script.name, p.name)),
        None => Ok(()),
    }
}

/// What stands for an object in a list of the format language, followed by its position.
const OBJECT: &str = "\u{0}object ";

fn single() -> String {
    tr("An expression of a script reads single values: name an element of a list by its position, as in pages[1].name").to_string()
}

/// Every name `expr` reads is one of `known` (or a constant), and it reads no names of the elements of a list, as a filter does.
fn uses(expr: &Expr, known: &[&str]) -> Result<(), String> {
    if !format_lang::scoped_paths(expr).is_empty() {
        return Err(single());
    }
    match format_lang::names(expr).into_iter().find(|n| !known.contains(&n.as_str()) && n != "pi" && n != "e") {
        Some(n) => Err(coded(ErrorKind::NotFound, tr_fmt!("Unknown name {} in the formula", n))),
        None => Ok(()),
    }
}

fn check_args(step: &Step, params: Vec<Param>, known: &[&str]) -> Result<(), String> {
    let args = crate::builtin::current_names(&step.command, &step.args);
    let (mut literal, mut computed) = (Map::new(), Map::new());
    for (name, value) in args {
        let mut found = Vec::new();
        expressions(&value, &mut found);
        for e in &found {
            uses(&parse(e)?, known)?;
        }
        if found.is_empty() { literal.insert(name, value) } else { computed.insert(name, value) };
    }
    if let Some(name) = computed.keys().find(|n| !params.iter().any(|p| p.name == n.as_str())) {
        let known: Vec<&str> = params.iter().map(|p| p.name.as_ref()).collect();
        return Err(coded(ErrorKind::NotFound, tr_fmt!("Unknown parameter: {} (known: {})", name, known.join(", "))));
    }
    // What an expression gives is checked when the step runs.
    let rest: Vec<Param> = params.into_iter().filter(|p| !computed.contains_key(p.name.as_ref())).collect();
    params::check(&rest, &literal)
}

/// What the expressions of a script read: its parameters, the element of a `for_each` and the kept answers, as JSON.
struct Scope(Map<String, Value>);

impl Scope {
    /// The JSON the names lead to; what an object does not have is null.
    fn at(&self, steps: &[format_lang::Step]) -> Result<&Value, ResolveError> {
        let mut at: Option<&Value> = None;
        for s in steps {
            let next = match at {
                None => self.0.get(&s.name).ok_or(ResolveError::Unknown)?,
                Some(Value::Object(o)) => o.get(&s.name).unwrap_or(&Value::Null),
                Some(Value::Null) => &Value::Null,
                Some(_) => return Err(ResolveError::Message(tr_fmt!("{} is no part of a single value", s.name))),
            };
            at = Some(match (&s.index, next) {
                (None, v) => v,
                // Counted from 1, as in the sets of the format language.
                (Some(i), Value::Array(l)) => {
                    let format_lang::Value::Num(i) = *i else { return Err(ResolveError::Message(single())) };
                    if i >= 1.0 && i.fract() == 0.0 { l.get(i as usize - 1).unwrap_or(&Value::Null) } else { &Value::Null }
                }
                (Some(_), Value::Null) => &Value::Null,
                (Some(_), _) => return Err(ResolveError::Message(tr_fmt!("{} is no list", s.name))),
            });
        }
        at.ok_or(ResolveError::Unknown)
    }

    fn evaluate(&mut self, expr: &Expr) -> Result<format_lang::Value, String> {
        match format_lang::evaluate(expr, self, &Options::default()).value {
            format_lang::Value::Error(e) => Err(e),
            v if holds_object(&v) => Err(single()),
            v => Ok(v),
        }
    }

    /// The JSON an expression gives: a path the value as it is (ids, lists and objects too), a calculation its result.
    fn json(&mut self, text: &str) -> Result<Value, String> {
        let expr = parse(text)?;
        if let Kind::Path(segs) = &expr.kind {
            if let Some(steps) = self.steps(segs)? {
                return self.at(&steps).cloned().map_err(|e| match e {
                    ResolveError::Message(m) => m,
                    ResolveError::Unknown => tr_fmt!("Unknown name {} in the formula", text),
                });
            }
        }
        self.evaluate(&expr).map(to_json)
    }

    /// The names of a path with their indexes evaluated; `None` for a constant.
    fn steps(&mut self, segs: &[Seg]) -> Result<Option<Vec<format_lang::Step>>, String> {
        if !segs.first().is_some_and(|s| self.0.contains_key(&s.name)) {
            return Ok(None);
        }
        let mut out = Vec::with_capacity(segs.len());
        for s in segs {
            let index = s.index.as_deref().map(|i| self.evaluate(i)).transpose()?;
            out.push(format_lang::Step { name: s.name.clone(), index, start: s.span.start });
        }
        Ok(Some(out))
    }

    /// `v` with its expressions replaced by what they give.
    fn fill(&mut self, v: &Value) -> Result<Value, String> {
        if let Some(e) = expression(v) {
            return self.json(e);
        }
        Ok(match v {
            Value::Array(l) => Value::Array(l.iter().map(|v| self.fill(v)).collect::<Result<_, _>>()?),
            Value::Object(o) => Value::Object(o.iter().map(|(k, v)| Ok((k.clone(), self.fill(v)?))).collect::<Result<_, String>>()?),
            v => v.clone(),
        })
    }
}

impl Resolve for Scope {
    fn path(&mut self, steps: &[format_lang::Step]) -> Result<format_lang::Value, ResolveError> {
        from_json(self.at(steps)?).ok_or_else(|| ResolveError::Message(tr_fmt!("{} is no single value", steps.last().map_or("", |s| &s.name))))
    }
}

/// A JSON value in the format language; `None` for an object, which it does not have. An object in a list is only counted: its
/// position stands for it ([`OBJECT`]), so that a long list of answers stays small.
fn from_json(v: &Value) -> Option<format_lang::Value> {
    Some(match v {
        Value::Null => format_lang::Value::Empty,
        Value::Bool(b) => format_lang::Value::Bool(*b),
        Value::Number(n) => format_lang::Value::Num(n.as_f64()?),
        Value::String(s) => format_lang::Value::Text(s.clone()),
        Value::Array(l) => format_lang::Value::List(l.iter().enumerate().map(|(i, v)| from_json(v).unwrap_or_else(|| format_lang::Value::Text(format!("{OBJECT}{i}")))).collect()),
        Value::Object(_) => return None,
    })
}

fn holds_object(v: &format_lang::Value) -> bool {
    match v {
        format_lang::Value::Text(t) => t.contains(OBJECT),
        format_lang::Value::List(l) => l.iter().any(holds_object),
        _ => false,
    }
}

fn to_json(v: format_lang::Value) -> Value {
    match v {
        format_lang::Value::Empty => Value::Null,
        format_lang::Value::Bool(b) => b.into(),
        // A whole number is one: ids and counts are integers.
        format_lang::Value::Num(x) if x.fract() == 0.0 && x.abs() < 9e15 => (x as i64).into(),
        format_lang::Value::Num(x) => x.into(),
        format_lang::Value::List(l) => l.into_iter().map(to_json).collect(),
        v => v.text().into(),
    }
}

/// About how many bytes `v` takes.
fn weight(v: &Value) -> usize {
    let held: usize = match v {
        Value::String(s) => s.len(),
        Value::Array(l) => l.iter().map(weight).sum(),
        Value::Object(o) => o.iter().map(|(k, v)| k.len() + weight(v)).sum(),
        _ => 0,
    };
    held + 8
}

/// Counts an answer that is kept; an error when the script keeps too much.
fn keep(answer: &Value, kept: &mut usize) -> Result<(), String> {
    *kept += weight(answer);
    if *kept > MAX_KEPT { Err(tr_fmt!("A script keeps at most {} MB of answers", MAX_KEPT / 1_000_000)) } else { Ok(()) }
}

/// Runs the steps of `script` in `batch`. The answer has the number of commands run and the kept answers. An error names
/// the step; the caller takes the batch back.
pub(crate) fn run(plugins: &Plugins, script: &Script, batch: &mut DynamicBatch, args: &Map<String, Value>) -> Result<Value, String> {
    // The project may come from another program or miss a plugin.
    validate(script, &|name| plugins.command(name).map(|c| c.params.clone()))?;
    let given = |p: &Param| args.get(p.name.as_ref()).filter(|v| !v.is_null()).or(p.default.as_ref()).cloned().unwrap_or_default();
    let mut scope = Scope(script.params.iter().map(|p| (p.name.to_string(), given(p))).collect());
    let (mut results, mut runs, mut elements_seen, mut kept) = (Map::new(), 0, 0, 0);
    for (i, step) in script.steps.iter().enumerate() {
        let failed = |e: String| coded(kind_of(&e), tr_fmt!("Step {} of the script ({}) failed, the script was taken back: {}", i, step.command, e));
        let answer = if step.for_each.is_empty() {
            let answer = run_step(plugins, step, batch, &mut scope, &mut runs).map_err(failed)?.unwrap_or_default();
            if !step.result.is_empty() {
                keep(&answer, &mut kept).map_err(failed)?;
            }
            answer
        } else {
            let elements = match scope.json(&step.for_each).map_err(failed)? {
                Value::Array(l) => l,
                Value::Null => Vec::new(),
                _ => return Err(failed(tr_fmt!("{} is no list", step.for_each))),
            };
            let mut answers = Vec::new();
            for element in elements {
                elements_seen += 1;
                if elements_seen > MAX_ELEMENTS {
                    return Err(failed(tr_fmt!("A script goes through at most {} elements of its lists", MAX_ELEMENTS)));
                }
                scope.0.insert(step.element().into(), element);
                let answer = run_step(plugins, step, batch, &mut scope, &mut runs).map_err(failed)?;
                // An answer nobody asked for is not held.
                if let Some(answer) = answer.filter(|_| !step.result.is_empty()) {
                    keep(&answer, &mut kept).map_err(failed)?;
                    answers.push(answer);
                }
            }
            scope.0.remove(step.element());
            answers.into()
        };
        if !step.result.is_empty() {
            scope.0.insert(step.result.clone(), answer.clone());
            results.insert(step.result.clone(), answer);
        }
    }
    Ok(serde_json::json!({ "runs": runs, "results": results }))
}

/// The answer of one call of the command of `step`; `None` when its condition does not hold.
fn run_step(plugins: &Plugins, step: &Step, batch: &mut DynamicBatch, scope: &mut Scope, runs: &mut usize) -> Result<Option<Value>, String> {
    if !step.condition.is_empty() && !scope.evaluate(&parse(&step.condition)?)?.truth() {
        return Ok(None);
    }
    *runs += 1;
    if *runs > MAX_RUNS {
        return Err(tr_fmt!("A script runs at most {} commands", MAX_RUNS));
    }
    let command = plugins.command(&step.command).ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("Unknown command: {}", step.command)))?;
    let args = step.args.iter().map(|(k, v)| Ok((k.clone(), scope.fill(v)?))).collect::<Result<Map<_, _>, String>>()?;
    let mut args = crate::builtin::current_names(&step.command, &args);
    // The front end's own limits (the folder and the tools of an MCP server) hold for each command as if it were called alone.
    if let Some(guard) = &plugins.step_guard {
        guard(batch.project(), command, &mut args)?;
    }
    // Who runs a script does not see which PLC it names: it never reaches a machine outside the simulation, also where the
    // caller could (the command line allows every PLC, since there the user names it).
    if let Some(plc) = outside_plc(plugins, &step.command, &args) {
        return Err(coded(ErrorKind::Refused, tr_fmt!("A script does not run the PLC {}: it is outside the simulation", plc)));
    }
    batch.step_command(plugins, command, &args).map(Some)
}

#[cfg(test)]
mod tests;
