//! The rows of the roots on routes: the wires, cables and tubes routed in 3D and their bundles, the
//! field cables and the equipotential bonding.

use super::{measured, text_value, DerivedRows};
use openecraft_core::field::{bonding, Plan};
use openecraft_core::format_lang::Value;
use openecraft_core::model::Project;
use openecraft_core::properties::DerivedKind;
use openecraft_core::routing3d::Routing;
use openecraft_core::units::UnitGroup;
use openecraft_i18n::tr;

/// A length of a route as the lists show it, `–` when it is not routed.
fn shown(routed: bool, text: String) -> Value {
    text_value(&if routed { text } else { "–".into() })
}

/// Texts as a list, as [`super::list_value`] makes it.
fn list<'a>(texts: impl ExactSizeIterator<Item = &'a str>) -> Value {
    if texts.len() == 0 {
        Value::Empty
    } else {
        Value::List(texts.map(text_value).collect())
    }
}

fn count(n: usize) -> Value {
    Value::Num(n as f64)
}

/// The routed wires, cables and tubes in the order of the routing list: its cells, the lengths in mm (empty when not
/// routed from end to end) and whether it is. They lead nowhere, as there.
pub(super) fn routes(prj: &Project, r: &Routing) -> DerivedRows {
    let rows = r
        .items
        .iter()
        .enumerate()
        // The cores of a stripped cable are cut with it.
        .filter(|(_, it)| it.core.is_none())
        .map(|(i, it)| {
            let names: Vec<&str> = it.enclosures.iter().filter_map(|&k| prj.layout.enclosures.get(k)).map(|e| e.name.as_str()).collect();
            let routed = it.whole();
            let mm = |v: f32| if routed { measured(v, UnitGroup::Length, "mm") } else { Value::Empty };
            let values = vec![
                text_value(it.kind.title()),
                text_value(&it.label),
                text_value(&it.ends[0].tag),
                text_value(&it.ends[1].tag),
                text_value(it.class.title()),
                text_value(&names.join(" / ")),
                mm(it.length),
                mm(it.cut),
                mm(it.free),
                shown(routed, format!("{:.0}", it.length)),
                shown(routed, format!("{:.0}", it.cut)),
                shown(routed, format!("{:.0}", it.free)),
                count(r.bundles_of(i).len()),
                Value::Bool(routed),
                text_value(&it.status_text()),
            ];
            (values, None)
        })
        .collect();
    DerivedRows::new(DerivedKind::Route, rows)
}

/// The bundles in the order of the bundle list: their name (`B1`), what they hold, their diameter and length in mm, the
/// classes and labels of their contents as lists, their branches and cable ties.
pub(super) fn bundles(r: &Routing) -> DerivedRows {
    let rows = r
        .bundles
        .iter()
        .enumerate()
        .map(|(bi, b)| {
            let classes = list(b.classes.iter().map(|c| c.title()));
            let labels = list(b.items.iter().map(|&i| r.items[i].label.as_str()));
            let values = vec![
                text_value(&format!("B{}", bi + 1)),
                count(b.items.len()),
                measured(b.diameter, UnitGroup::Length, "mm"),
                text_value(&format!("{:.1}", b.diameter)),
                measured(b.length, UnitGroup::Length, "mm"),
                text_value(&format!("{:.0}", b.length)),
                classes,
                count(r.branches.iter().filter(|x| x.bundles.contains(&bi)).count()),
                count(b.ties.len()),
                labels,
            ];
            (values, None)
        })
        .collect();
    DerivedRows::new(DerivedKind::Bundle, rows)
}

/// The field cables in the order of the field cable routing: their cells, the lengths in metres (empty when not routed)
/// and whether they are routed. They lead nowhere, as there.
pub(super) fn field_cables(prj: &Project, plan: &Plan) -> DerivedRows {
    let f = &prj.field;
    let rows = plan
        .cables
        .iter()
        .map(|c| {
            let route: Vec<String> = c.segments.iter().map(|&s| f.segment_name(s)).collect();
            let routed = c.routed();
            let m = |v: f32| if routed { measured(v, UnitGroup::Length, "m") } else { Value::Empty };
            let values = vec![
                text_value(&c.cable),
                text_value(&c.ends[0]),
                text_value(&c.ends[1]),
                text_value(c.class.title()),
                text_value(&route.join(" › ")),
                m(c.network),
                m(c.length),
                m(c.cut),
                shown(routed, format!("{:.1}", c.network)),
                shown(routed, format!("{:.1}", c.length)),
                shown(routed, format!("{:.1}", c.cut)),
                Value::Bool(routed),
                text_value(&c.status_text()),
            ];
            (values, None)
        })
        .collect();
    DerivedRows::new(DerivedKind::FieldCable, rows)
}

/// The bonding conductors, then the bonding points (`point`) with whether they reach the main earthing terminal
/// (`bonded`, and as `state` in the language of the report), in the order of the equipotential bonding. They lead
/// nowhere, as there.
pub(super) fn bonding(prj: &Project) -> DerivedRows {
    let mut rows: Vec<_> = prj
        .field
        .bonds
        .iter()
        .map(|b| {
            let values = vec![
                text_value(&b.a),
                text_value(&b.b),
                text_value(b.kind.title()),
                text_value(&b.cross_section),
                measured(b.length, UnitGroup::Length, "m"),
                text_value(&format!("{:.1}", b.length)),
                text_value(&b.part),
                Value::Bool(false),
                Value::Empty,
                Value::Empty,
            ];
            (values, None)
        })
        .collect();
    rows.extend(bonding::points(prj).into_iter().map(|p| {
        let state = if p.bonded { tr("bonded") } else { tr("not bonded") };
        let values = vec![text_value(&p.name), Value::Empty, text_value(p.kind.title()), Value::Empty, Value::Empty, Value::Empty, Value::Empty, Value::Bool(true), Value::Bool(p.bonded), text_value(state)];
        (values, None)
    }));
    DerivedRows::new(DerivedKind::Bonding, rows)
}
