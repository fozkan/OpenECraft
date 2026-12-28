//! Functions that exist in the project data but are not placed in the schematic yet
//! (in the spirit of EPLAN's navigators with unplaced functions): the channels of PLC
//! cards with a device description that have no input / output symbol, the functions of
//! the parts assigned to a device that no symbol uses and the pins defined on a plug. Each comes with
//! the symbol, device tag and designation to place it with.

use crate::model::Project;
use crate::parts::{self, FnKind, PartsDb};
use std::collections::{HashMap, HashSet};

/// Something to place: the symbol, the device tag, the label (PLC address) and the
/// connection point designations.
#[derive(Clone, Debug, PartialEq)]
pub struct Unplaced {
    pub tag: String,
    pub symbol: &'static str,
    pub label: String,
    pub pins: Vec<String>,
    /// What it is, e.g. `I0.3` or `NO 13-14`.
    pub title: String,
}

/// The first built-in symbol that stands for a function kind.
pub fn symbol_for(kind: FnKind) -> Option<&'static str> {
    symbol_with_pins(kind, 0)
}

/// The symbol of a function with `pins` connection points: a generic function says
/// nothing about its graphics, so it is a black box with room for its connection
/// points (not the first generic symbol of the library, an earth electrode).
pub fn symbol_with_pins(kind: FnKind, pins: usize) -> Option<&'static str> {
    if kind == FnKind::Generic {
        return Some(match pins {
            0..=2 => "box1",
            3..=4 => "box2",
            _ => "box4",
        });
    }
    crate::symbols::library().iter().map(|d| d.key).find(|k| parts::kind_of_symbol(k) == Some(kind))
}

/// The symbol a part is placed with in the schematic and its connection point
/// designations: those of its first function that has a symbol (a contactor's coil,
/// a breaker's main contacts). `None` for parts without one (enclosures, rails).
pub fn part_symbol(part: &parts::Part) -> Option<(&'static str, Vec<String>)> {
    if !part.symbol.is_empty() {
        return None;
    }
    part.functions.iter().find_map(|f| {
        let pins = f.pin_list();
        symbol_with_pins(f.kind, pins.len()).map(|s| (s, pins))
    })
}

/// Why a symbol of the project cannot stand for a part ([`part_symbol_as`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Mismatch {
    /// The project has no symbol of the key.
    Unknown,
    /// The symbol's connection points (given) are those of no function of the part.
    Pins(Vec<String>),
}

/// A symbol of the project (a drawn or imported one) placed for a part and its
/// connection point designations: the symbol's own when they are those of one of the
/// part's functions, in any order; the function's when the symbol names none of its
/// as many points. A part whose functions name no connection points takes any symbol.
pub fn part_symbol_as(prj: &Project, part: &parts::Part, key: &str) -> Result<(&'static str, Vec<String>), Mismatch> {
    let def = prj.symbol(key).ok_or(Mismatch::Unknown)?;
    let own: Vec<String> = def.pins.iter().map(|p| p.label.trim().to_string()).collect();
    let functions: Vec<Vec<String>> = part.functions.iter().map(|f| f.pin_list()).filter(|p| !p.is_empty()).collect();
    if functions.is_empty() {
        return Ok((def.key, own));
    }
    let sorted = |pins: &[String]| {
        let mut pins = pins.to_vec();
        pins.sort();
        pins
    };
    if own.iter().all(String::is_empty) {
        if let Some(pins) = functions.into_iter().find(|f| f.len() == own.len()) {
            return Ok((def.key, pins));
        }
    } else if functions.iter().any(|f| sorted(f) == sorted(&own)) {
        return Ok((def.key, own));
    }
    Err(Mismatch::Pins(own))
}

/// Channels of the PLC cards (with a device description) without a symbol, per card
/// in address order. The pages are read once for all cards while the symbols of the devices are kept
/// (`properties::keep_device_symbols`); without them once more for every channel linked to others.
pub fn plc_channels(prj: &Project) -> Vec<Unplaced> {
    let mut out = Vec::new();
    let mut symbols: HashMap<&str, Vec<&crate::model::SymbolInst>> = HashMap::new();
    for s in prj.pages.iter().flat_map(|p| &p.symbols) {
        symbols.entry(s.tag.as_str()).or_default().push(s);
    }
    let mut channels: HashMap<&str, Vec<(&crate::model::SymbolInst, usize)>> = HashMap::new();
    for (pi, si, index) in crate::model::plc_hw::bindings::placed(prj) {
        let s = &prj.pages[pi].symbols[si];
        channels.entry(s.tag.as_str()).or_default().push((s, index));
    }
    let mut kept: HashMap<&str, Vec<&crate::model::plc_hw::CardPoint>> = HashMap::new();
    for (card, p) in crate::plc::unplaced_points(prj) {
        kept.entry(card).or_default().push(p);
    }
    let cards = crate::plc::cards(prj);
    // The PLC functions of the parts of the cards and those of them still open, which give a free channel its
    // connection point and channel data (F10.2).
    let plc = |k: FnKind| matches!(k, FnKind::PlcInput | FnKind::PlcOutput | FnKind::PlcAnalogInput | FnKind::PlcAnalogOutput);
    let templates: HashMap<&str, Vec<parts::FunctionTemplate>> = cards.iter()
        .map(|c| (c.as_str(), parts::available_functions(prj, None, c).into_iter().filter(|t| plc(t.kind)).collect::<Vec<_>>()))
        .filter(|(_, t)| !t.is_empty()).collect();
    let mut open: HashMap<&str, Vec<parts::FunctionTemplate>> = HashMap::new();
    if !templates.is_empty() {
        for (tag, list) in parts::all_reserve_functions(prj, None) {
            open.insert(tag, list.into_iter().filter(|t| plc(t.kind)).collect());
        }
    }
    let is_input = |t: &parts::FunctionTemplate| matches!(t.kind, FnKind::PlcInput | FnKind::PlcAnalogInput);
    for card in &cards {
        let own = symbols.get(card.as_str()).map(Vec::as_slice).unwrap_or_default();
        let first = out.len();
        for p in kept.get(card.as_str()).into_iter().flatten() {
            out.push(kept_point(card, p));
        }
        let mut families = HashSet::new();
        let mut occupied = HashSet::new();
        for s in own {
            let Some(def) = prj.symbol(&s.sym) else { continue };
            if let Some(c) = &def.plc_channel {
                families.insert(c.family.clone());
                occupied.insert((c.family.clone(), c.input, c.index));
            }
        }
        for symbol in &*prj.symbols {
            let Some(c) = symbol.plc_channel.as_ref().filter(|c| families.contains(&c.family)) else { continue };
            if !occupied.insert((c.family.clone(), c.input, c.index)) { continue; }
            let Some(def) = prj.symbol(&symbol.key) else { continue };
            let label = c.address_for(prj, card);
            let pin = c.signal_terminal().or_else(|| symbol.pins.first().map(|pin| pin.label.as_str())).unwrap_or("");
            let title = if label == c.designation { format!("{label}  ({pin})") } else { format!("{}  {}  ({pin})", c.designation, label) };
            out.push(Unplaced { tag: card.clone(), symbol: def.key, label, pins: symbol.pins.iter().map(|p| p.label.clone()).collect(), title });
        }
        let Some(desc) = crate::plc_hw::description_of(prj, card) else { continue };
        let mut placed: HashSet<crate::plc::AddressKey> =
            own.iter().map(|s| crate::plc::address_key(&s.label)).collect();
        placed.extend(kept.get(card.as_str()).into_iter().flatten().filter(|p| !p.address.trim().is_empty()).map(|p| crate::plc::address_key(&p.address)));
        let mut hardware=HashSet::new();
        let module=own.iter().filter_map(|s|prj.symbol(&s.sym)).max_by_key(|d|d.plc_channels.len());
        for &(s,index) in channels.get(card.as_str()).into_iter().flatten() {
            let Some(def)=prj.symbol(&s.sym) else {continue;};let c=&def.plc_channels[index];
            if let Some(input)=c.input {
                let number=crate::model::plc_hw::bindings::index(prj,s.id,index).unwrap_or(c.index);
                let ordinal=module.as_ref().filter(|d|d.plc_channels.iter().any(|c|c.input==Some(!input)))
                    .and_then(|d|d.plc_channels.iter().filter(|c|c.input==Some(input)).position(|c|c.index==number)).unwrap_or(usize::from(number));
                hardware.insert((input,ordinal as u32));
            }
            let address=crate::model::plc_hw::bindings::value(prj,s.id,index,"address").unwrap_or_default();
            if !address.is_empty() {placed.insert(crate::plc::address_key(&address));}
        }
        let analog=matches!(desc.kind,crate::model::devdesc::ModuleKind::AnalogInput|crate::model::devdesc::ModuleKind::AnalogOutput);
        for (input, n, symbol) in [(true, desc.inputs, if analog {"plc_ai"} else {"plc_in"}), (false, desc.outputs, if analog {"plc_ao"} else {"plc_out"})] {
            // A card whose part has PLC templates offers its open ones in this direction, each on the next free
            // address, with their connection points and channel data (F10.2); another card, and a direction none of
            // the templates has, its free addresses.
            let serves = |t: &parts::FunctionTemplate| is_input(t) == input || crate::model::plc_hw::signal_functions(&t.signal_type).iter().any(|f| f.0 == input);
            let templated = templates.get(card.as_str()).is_some_and(|list| list.iter().any(serves));
            let mut offered = open.get(card.as_str()).into_iter().flatten()
                .filter(|t| is_input(t) == input)
                .filter(|t| !kept.get(card.as_str()).into_iter().flatten().any(|p| t.pin_list().iter().any(|pin| pin == p.designation.trim())));
            for ch in 0..n {
                let addr = if analog { crate::plc_hw::card_word_address(prj, card, input, ch, None) } else { crate::plc_hw::card_address(prj, card, input, ch) };
                if hardware.contains(&(input,ch)) || placed.contains(&crate::plc::address_key(&addr)) || out[first..].iter().any(|p| p.label == addr) {
                    continue;
                }
                if !templated {
                    out.push(Unplaced { tag: card.clone(), symbol, label: addr.clone(), pins: Vec::new(), title: addr });
                    continue;
                }
                let Some(t) = offered.next() else { break };
                let pins = t.pin_list();
                let designation = Some(pins.join("-")).filter(|d| *d != addr).unwrap_or_default();
                let title = [addr.as_str(), &designation, &t.channel, &t.signal_type, &t.signal_range, &t.description]
                    .into_iter().map(str::trim).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  ");
                let symbol = match t.kind { FnKind::PlcOutput => "plc_out", FnKind::PlcAnalogInput => "plc_ai", FnKind::PlcAnalogOutput => "plc_ao", _ => "plc_in" };
                out.push(Unplaced { tag: card.clone(), symbol, label: addr, pins, title });
            }
        }
    }
    out
}

/// A point a card keeps without a symbol (F10.2): placed with the symbol of its first signal function (a digital
/// input without one, E-10-013), its address and designation.
fn kept_point(card: &str, p: &crate::model::plc_hw::CardPoint) -> Unplaced {
    let symbol = match crate::model::plc_hw::signal_functions(&p.signal_type).first() {
        Some((false, false)) => "plc_out",
        Some((true, true)) => "plc_ai",
        Some((false, true)) => "plc_ao",
        _ => "plc_in",
    };
    let title = [p.designation.as_str(), &p.channel, &p.signal_type, &p.signal_range, &p.address, &p.comment]
        .into_iter().map(str::trim).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  ");
    Unplaced { tag: card.to_string(), symbol, label: p.address.trim().to_string(), pins: vec![p.designation.trim().to_string()], title }
}

/// Functions of the assigned parts that no placed symbol of the device uses (the
/// reserve contacts of the contact image, coils and other main functions too). The pages are read
/// once for all devices.
pub fn device_functions(prj: &Project, db: Option<&PartsDb>) -> Vec<Unplaced> {
    let mut out = Vec::new();
    for (tag, open) in parts::all_reserve_functions(prj, db) {
        // Terminals, plug pins and PLC points have their own numbering (strips, plugs,
        // PLC channels).
        let own = |k: FnKind| matches!(k, FnKind::Terminal | FnKind::PlugPin | FnKind::PlcInput | FnKind::PlcOutput | FnKind::PlcAnalogInput | FnKind::PlcAnalogOutput);
        for f in open.into_iter().filter(|f| !own(f.kind)) {
            let pins = f.pin_list();
            let Some(symbol) = symbol_with_pins(f.kind, pins.len()) else { continue };
            let title = [f.kind.title(), &pins.join("-"), f.description.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
            out.push(Unplaced { tag: tag.to_string(), symbol, label: String::new(), pins, title });
        }
    }
    out
}

/// The pins of the definitions of the plugs that no symbol shows, each with the symbol of its side.
pub fn plug_pins(prj: &Project) -> Vec<Unplaced> {
    let mut out = Vec::new();
    for tag in prj.plugs.iter().filter(|(_, d)| d.definition.is_some()).map(|(t, _)| t) {
        for (label, kind) in crate::plugs::open_pins(prj, tag) {
            let symbol = crate::plugs::pin_symbol(kind);
            let title = format!("{} {label}", prj.symbol(symbol).map(|d| openecraft_i18n::tr(d.name)).unwrap_or_default());
            out.push(Unplaced { tag: tag.clone(), symbol, label, pins: Vec::new(), title });
        }
    }
    out
}

/// Potentials defined in the project that no potential connection point carries yet,
/// with the potential symbol of their name (the custom one otherwise).
pub fn potentials(prj: &Project) -> Vec<Unplaced> {
    let used: HashSet<&str> = prj
        .pages
        .iter()
        .flat_map(|p| p.symbols.iter())
        .filter(|s| prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == crate::symbols::Func::Potential))
        .map(|s| s.label.as_str())
        .collect();
    prj.potentials
        .iter()
        .filter(|p| !p.name.trim().is_empty() && !used.contains(p.name.as_str()))
        .map(|p| {
            let symbol = crate::symbols::library()
                .iter()
                .find(|d| d.func == crate::symbols::Func::Potential && d.key.starts_with("pot") && d.default_label == p.name)
                .map(|d| d.key)
                .unwrap_or("pot");
            let title = if p.description.is_empty() { p.name.clone() } else { format!("{}  {}", p.name, p.description) };
            Unplaced { tag: String::new(), symbol, label: p.name.clone(), pins: Vec::new(), title }
        })
        .collect()
}

#[cfg(test)]
mod tests;
