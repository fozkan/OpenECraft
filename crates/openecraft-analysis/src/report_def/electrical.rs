//! The rows of the roots of the electrical verification: the safety functions and the rule checks.

use super::{text_value, DerivedRows};
use crate::reports::electrical_reports::{num, ok};
use openecraft_core::format_lang::Value;
use openecraft_core::model::Project;
use openecraft_core::netlist::Connection;
use openecraft_core::properties::DerivedKind;
use openecraft_core::safety::{evaluate, pl_text};
use openecraft_i18n::tr;

/// A calculated value as a number with the digits an `f32` has; empty without one.
fn number(x: Option<f32>) -> Value {
    x.and_then(|x| x.to_string().parse::<f64>().ok()).filter(|x| x.is_finite()).map_or(Value::Empty, Value::Num)
}

/// The subsystems of each safety function, then a row of the function: its name, the subsystem (`Safety function` on
/// the row of the function) and what it is as `kind` (`subsystem` or `function`, the same in every language), category,
/// DCavg, MTTFd and PFHd as numbers and as the safety functions show them (`dc_text`, `mttfd_text`, `pfh_text`), the PL,
/// then on the row of the function the required PL, the result and whether it is `met`.
pub(super) fn safety(prj: &Project) -> DerivedRows {
    let pfh = |p: Option<f32>| p.map(|p| format!("{p:.2e}")).unwrap_or_else(|| "–".into());
    let mut rows = Vec::new();
    for f in &prj.electrical.safety {
        let e = evaluate(prj, f);
        for (s, r) in f.subsystems.iter().zip(&e.subsystems) {
            let values = vec![
                text_value(&f.name),
                text_value(&s.name),
                text_value("subsystem"),
                text_value(s.category.title()),
                number(Some(r.dc)),
                text_value(&num(r.dc, 0)),
                number(r.mttfd),
                text_value(&r.mttfd.map(|m| num(m, 1)).unwrap_or_else(|| "–".into())),
                number(r.pfh),
                text_value(&pfh(r.pfh)),
                text_value(&pl_text(r.pl)),
                Value::Empty,
                Value::Empty,
                Value::Empty,
            ];
            rows.push((values, None));
        }
        let values = vec![
            text_value(&f.name),
            text_value(tr("Safety function")),
            text_value("function"),
            Value::Empty,
            Value::Empty,
            Value::Empty,
            Value::Empty,
            Value::Empty,
            number(e.pfh),
            text_value(&pfh(e.pfh)),
            text_value(&pl_text(e.achieved)),
            text_value(&pl_text(Some(f.required))),
            text_value(&ok(e.is_met())),
            Value::Bool(e.is_met()),
        ];
        rows.push((values, None));
    }
    DerivedRows::new(DerivedKind::Safety, rows)
}

/// The rules of the active rule sets, each leading to the first violation with a place: its set, its message, how
/// many items it `checked`, how many are `violations` and the first eight of them (`items`, `…` after them).
pub(super) fn rule_checks(prj: &Project, conns: &[Connection]) -> DerivedRows {
    let rows = openecraft_core::rules::verify(prj, conns)
        .into_iter()
        .map(|r| {
            let mut items: Vec<String> = r.failed.iter().take(8).map(|i| i.label.clone()).collect();
            if r.failed.len() > 8 {
                items.push("…".into());
            }
            let target = r.failed.iter().find_map(|i| i.target.filter(|t| t.1 != 0));
            let values = vec![text_value(&r.set), text_value(&r.check.message), Value::Num(r.checked as f64), Value::Num(r.failed.len() as f64), text_value(&items.join(", "))];
            (values, target)
        })
        .collect();
    DerivedRows::new(DerivedKind::RuleCheck, rows)
}
