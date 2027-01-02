//! What does not go together when one device joins another ([`placement_ops::merge_device`], roadmap F04.7): listed
//! before it happens, with the choice of the values that stay.

use crate::model::{Project, SymbolInst};
use crate::symbols::Func;
use crate::{placement_ops, properties};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeSet;

/// The key of the description of a device, which is no property row.
const DESCRIPTION: &str = "device.description";

/// Something both devices have and only one of them can keep, or that is there twice afterwards.
#[derive(Clone, Debug, PartialEq)]
pub enum Conflict {
    /// Both have a value of the property and the values differ: `kept` of the device joined stays, unless the other
    /// one is taken.
    Value { key: String, title: String, kept: String, dropped: String },
    /// Both have a main part: that of the device joined stays the main part, the other becomes a further part.
    MainPart { kept: String, added: String },
    /// Both have a main function: the device has as many afterwards.
    MainFunctions { count: usize },
    /// Connection point designations functions of both have.
    ConnectionPoints { designations: Vec<String> },
}

fn functions<'a>(prj: &'a Project, tag: &'a str) -> impl Iterator<Item = &'a SymbolInst> {
    // The functions kept unplaced join the device with their data.
    prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| &p.symbols).chain(prj.unplaced_functions()).filter(move |s| s.tag == tag && !s.is_placement() && !s.is_cable_symbol())
}

fn value(prj: &Project, tag: &str, key: &str) -> Option<String> {
    if key == DESCRIPTION {
        return prj.devices.get(tag).map(|d| d.description.clone()).filter(|d| !d.is_empty());
    }
    properties::stored(prj, &properties::Object::Device(tag.into()), key).map(|v| v.into_owned()).filter(|v| !v.is_empty())
}

/// The property values the device `from` would lose by joining `into`.
fn values(prj: &Project, from: &str, into: &str) -> Vec<Conflict> {
    // Whether the parts are ordered is settled by the merge itself: parts of either that are ordered stay ordered.
    let keys = std::iter::once(DESCRIPTION.to_string()).chain(properties::own_device_keys(prj, from).into_iter().filter(|k| k != DESCRIPTION && k != "device.exclude_from_bom"));
    keys.filter_map(|key| {
        let (dropped, kept) = (value(prj, from, &key)?, value(prj, into, &key)?);
        let title = properties::def(prj, &key).map_or_else(|| key.clone(), |d| if d.unit.is_empty() { d.title_of(&key) } else { format!("{} ({})", d.title_of(&key), d.unit) });
        (kept != dropped).then_some(Conflict::Value { key, title, kept, dropped })
    })
    .collect()
}

/// What does not go together when the device `from` joins `into`. Nothing of it stops the merge; what does is
/// [`placement_ops::merge_problem`].
pub fn conflicts(prj: &Project, from: &str, into: &str) -> Vec<Conflict> {
    let mut out = values(prj, from, into);
    let main_part = |tag: &str| prj.devices.get(tag).and_then(|d| d.parts.first()).map(|p| p.number.clone());
    if let (Some(added), Some(kept)) = (main_part(from), main_part(into)) {
        out.push(Conflict::MainPart { kept, added });
    }
    let table = prj.symbol_table();
    let mains = |tag: &str| functions(prj, tag).filter(|s| table.get(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Main { .. }))).count();
    let (a, b) = (mains(from), mains(into));
    if a > 0 && b > 0 {
        out.push(Conflict::MainFunctions { count: a + b });
    }
    let points = |tag: &str| functions(prj, tag).flat_map(|s| &s.pins).filter(|p| !p.is_empty()).cloned().collect::<BTreeSet<_>>();
    let mut designations: Vec<String> = points(from).intersection(&points(into)).cloned().collect();
    if !designations.is_empty() {
        designations.sort_by(|a, b| crate::model::natural_cmp(a, b));
        out.push(Conflict::ConnectionPoints { designations });
    }
    out
}

/// Joins the device `from` with `into` as [`placement_ops::merge_device`] does, but the values of the properties `take`
/// are those of `from`. Refused for a property that is no conflict of the two.
pub fn merge(prj: &mut Project, from: &str, into: &str, take: &[String]) -> Result<(), String> {
    let found = values(prj, from, into);
    let mut taken = Vec::new();
    for wanted in take {
        let one = found.iter().find_map(|c| match c {
            Conflict::Value { key, dropped, .. } if key == wanted => Some((key.clone(), dropped.clone())),
            _ => None,
        });
        taken.push(one.ok_or_else(|| tr_fmt!("{} and {} have no different values of {}", from, into, wanted))?);
    }
    placement_ops::merge_device(prj, from, into);
    for (key, value) in taken {
        if key == DESCRIPTION {
            prj.devices.entry(into.to_string()).or_default().description = value;
        } else if value != into {
            // A device is not its own material owner or drive.
            properties::put(prj, &properties::Object::Device(into.into()), &key, &value);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
