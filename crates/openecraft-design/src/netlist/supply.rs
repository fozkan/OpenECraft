//! The supply connections: connection points that only a potential symbol reaches.

use super::{connection_key, Connection, Netlist, PinRef};
use crate::model::Project;
use crate::symbols::Func;
use std::collections::{HashMap, HashSet};

/// The name that the potential symbol or interruption point of the pin `q` gives its net, and
/// whether it is a potential symbol; none for other symbols and without a label. `symbols`: those
/// of the project ([`Project::symbol_table`]), taken once for many pins.
pub(crate) fn name_given<'a>(prj: &'a Project, symbols: &crate::symlib::Symbols, q: PinRef) -> Option<(&'a str, bool)> {
    let s = prj.pages.get(q.page).and_then(|page| page.symbols.get(q.sym)).filter(|s| !s.label.is_empty())?;
    let func = s.func(&*symbols.get(&s.sym)?);
    matches!(func, Func::Potential | Func::Interruption).then_some((s.label.as_str(), func == Func::Potential))
}

/// The connections from a potential symbol (`a`) to the connection points of devices that no connection of
/// `conns` ([`super::connections`]) has: a device alone on L2 is still wired to L2. A potential that joins
/// several devices is their connections already and gives none. In the order of the pages.
pub fn supply_connections(prj: &Project, nl: &Netlist, open: &Netlist, conns: &[Connection]) -> Vec<Connection> {
    let connected: HashSet<PinRef> = conns.iter().flat_map(|c| [c.a, c.b]).collect();
    let is_potential = |p: &PinRef| {
        let s = &prj.pages[p.page].symbols[p.sym];
        prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Potential)
    };
    let mut ends: Vec<(usize, PinRef, PinRef)> = Vec::new();
    for (i, net) in open.nets.iter().enumerate().filter(|(_, n)| !n.fluid) {
        let Some(first) = net.pins.iter().copied().find(is_potential) else { continue };
        for to in super::chained_pins(prj, net).into_iter().filter(|p| !connected.contains(p)) {
            let from = net.pins.iter().copied().find(|p| p.page == to.page && is_potential(p)).unwrap_or(first);
            ends.push((i, from, to));
        }
    }
    if ends.is_empty() {
        return Vec::new();
    }
    ends.sort_by_key(|(_, _, to)| to.page);
    let numbers = crate::wirenum::wire_numbers(prj, open, None);
    let mut passed = HashMap::new();
    ends.into_iter()
        .map(|(i, a, b)| {
            let net = &open.nets[i];
            let wires = crate::wirenum::wires_of(prj, net);
            let on_page: HashSet<u64> = net.wires.iter().filter(|w| w.0 == b.page).map(|w| w.1).collect();
            let wire = b.world(prj).and_then(|q| wires.iter().copied().find(|w| on_page.contains(&w.id) && (w.a.same(q) || w.b.same(q) || w.contact_inside(q))));
            let props = wire
                .and_then(|wire| crate::potentials::net_values(prj, nl, net, &mut passed).into_iter().find(|(id, _)| *id == wire.id))
                .map_or_else(|| crate::potentials::props_of(prj, nl, net), |(_, p)| p);
            let name = nl.pin_net.get(&(prj.pages[b.page].symbols[b.sym].id, b.pin)).map_or(&net.name, |&n| &nl.nets[n].name).clone();
            let data = crate::potentials::WireData::of(prj, &wires, &[]);
            let data = if wire.is_some_and(|w| !w.cable.is_empty()) { data } else { data.or_defaults(prj, &props.potential) };
            Connection {
                key: connection_key(prj, a, b),
                net: name.clone(),
                potential: name,
                a,
                b,
                color: props.color,
                cross_section: props.cross_section,
                wire_type: wire.map(|w| w.wire_type.clone()).filter(|t| !t.is_empty()).unwrap_or(data.wire_type),
                part: String::new(),
                length: 0.0,
                feedthroughs: Vec::new(),
                description: String::new(),
                number: wire.and_then(|w| numbers.get(&w.id)).cloned().unwrap_or_default(),
                cable: wire.map(|w| w.cable.clone()).unwrap_or_default(),
                core: wire.map(|w| crate::potentials::row_core(prj, net, w)).unwrap_or_default(),
                harness: String::new(),
                joint: "",
                wires: net.wires.as_slice().into(),
                route_traced: false,
                planned: false,
            }
        })
        .collect()
}
