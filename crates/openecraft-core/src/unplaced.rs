//! Functions that exist in the project data but are not placed in the schematic yet
//! (in the spirit of EPLAN's navigators with unplaced functions): the channels of PLC
//! cards with a device description that have no input / output symbol, the functions of
//! the parts assigned to a device that no symbol uses and the pins defined on a plug. Each comes with
//! the symbol, device tag and designation to place it with. Whole devices too:
//! those with a row in the device table and no symbol ([`devices`]), planned before they are
//! drawn ([`create_devices`]).

use crate::index::Index;
use crate::model::{natural_cmp, Project};
use crate::parts::{self, FnKind, PartsDb};
pub use crate::parts::{part_symbol_as, Mismatch};
use openecraft_i18n::tr_fmt;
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
    /// The hidden id of a function the project keeps unplaced with its data ([`stored`]); 0: made when it is placed.
    pub id: u64,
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

/// The built-in symbol a part is placed with in the schematic and its connection point
/// designations, when `symlib::ema::part_symbol` finds no other: those of its default function,
/// else of the first one that has a symbol (a contactor's coil, a breaker's main contacts).
/// `None` for parts without one (enclosures, rails).
pub fn part_symbol(part: &parts::Part) -> Option<(&'static str, Vec<String>)> {
    part.functions.iter().filter(|f| f.default).chain(&part.functions).find_map(|f| {
        let pins = f.pin_list();
        symbol_with_pins(f.kind, pins.len()).map(|s| (s, pins))
    })
}

/// The poles an imported symbol leaves out ([`lacks_poles`]) and the built-in symbol that has them.
#[derive(Clone, Debug, PartialEq)]
pub struct LacksPoles {
    /// The connection points of the poles the imported symbol does not have.
    pub missing: Vec<String>,
    /// The built-in symbol of the poles and its connection point designations.
    pub symbol: &'static str,
    pub pins: Vec<String>,
}

/// What the symbol variant the part is placed with lacks of the poles of its protective device or main switch:
/// the macros of some makers draw only the device connections. `None` when nobody has to be asked: the poles are
/// there or drawn by another variant, their points have no designation, or the part has its symbol chosen.
pub fn lacks_poles(part: &parts::Part) -> Option<LacksPoles> {
    use FnKind as K;
    if part.chosen_function().is_some() || part.chosen_eplan_variant().is_some() || !part.symbol.trim().is_empty() {
        return None;
    }
    let protects = |k: K| matches!(k, K::Breaker1 | K::Breaker2 | K::Breaker3 | K::Breaker4 | K::ResidualCurrent | K::MotorProtection | K::Disconnector3 | K::Disconnector4);
    let poles = part.functions.iter().find(|f| protects(f.kind))?;
    let pins = poles.pin_list();
    let missing = |variant: &serde_json::Value| -> Vec<String> {
        let points: Vec<&str> = variant["symbol"]["pins"].as_array().into_iter().flatten().map(|p| p["label"].as_str().unwrap_or_default().trim()).collect();
        let lacks: Vec<String> = pins.iter().filter(|p| !points.contains(&p.as_str())).cloned().collect();
        let unnamed = points.iter().filter(|p| p.is_empty()).count();
        if unnamed >= lacks.len() { Vec::new() } else { lacks }
    };
    let lacks = missing(part.default_eplan_variant()?);
    let drawn = part.eplan_variants.iter().any(|v| v["function_type"].as_u64() == Some(1) && missing(v).is_empty());
    if lacks.is_empty() || drawn {
        return None;
    }
    let symbol = symbol_with_pins(poles.kind, pins.len())?;
    let fits = crate::symbols::library().iter().any(|d| d.key == symbol && d.pins.len() == pins.len());
    fits.then_some(LacksPoles { missing: lacks, symbol, pins })
}

/// The symbol of an open function template and its connection point designations: the one it names when the
/// project has it with as many connection points, else the built-in one of its kind.
pub fn template_symbol(prj: &Project, t: &parts::FunctionTemplate) -> Option<(&'static str, Vec<String>)> {
    let named = if t.symbol.is_empty() { None } else { parts::function_symbol(prj, t, &t.symbol).ok() };
    named.or_else(|| {
        let pins = t.pin_list();
        symbol_with_pins(t.kind, pins.len()).map(|s| (s, pins))
    })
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
            out.push(Unplaced { tag: card.clone(), symbol: def.key, label, pins: symbol.pins.iter().map(|p| p.label.clone()).collect(), title, id: 0 });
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
                    out.push(Unplaced { tag: card.clone(), symbol, label: addr.clone(), pins: Vec::new(), title: addr, id: 0 });
                    continue;
                }
                let Some(t) = offered.next() else { break };
                let pins = t.pin_list();
                let designation = Some(pins.join("-")).filter(|d| *d != addr).unwrap_or_default();
                let title = [addr.as_str(), &designation, &t.channel, &t.signal_type, &t.signal_range, &t.description]
                    .into_iter().map(str::trim).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  ");
                let symbol = match t.kind { FnKind::PlcOutput => "plc_out", FnKind::PlcAnalogInput => "plc_ai", FnKind::PlcAnalogOutput => "plc_ao", _ => "plc_in" };
                out.push(Unplaced { tag: card.clone(), symbol, label: addr, pins, title, id: 0 });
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
    Unplaced { tag: card.to_string(), symbol, label: p.address.trim().to_string(), pins: vec![p.designation.trim().to_string()], title, id: 0 }
}

/// Functions of the assigned parts that no placed symbol of the device uses (the
/// reserve contacts of the contact image, coils and other main functions too). The pages are read
/// once for all devices.
pub fn device_functions(prj: &Project, db: Option<&PartsDb>) -> Vec<Unplaced> {
    let mut out = Vec::new();
    let mut kept = kept_pins(prj);
    for (tag, open) in parts::all_reserve_functions(prj, db) {
        for f in open.into_iter().filter(|f| !has_own_numbering(f.kind)) {
            if !is_kept(&mut kept, tag, &f) {
                out.extend(of_template(prj, tag, &f));
            }
        }
    }
    out
}

/// Terminals, plug pins and PLC points have their own numbering (strips, plugs, PLC channels).
fn has_own_numbering(k: FnKind) -> bool {
    matches!(k, FnKind::Terminal | FnKind::PlugPin | FnKind::PlcInput | FnKind::PlcOutput | FnKind::PlcAnalogInput | FnKind::PlcAnalogOutput)
}

/// The function of the device `tag` from the template `f`, if a symbol draws it.
fn of_template(prj: &Project, tag: &str, f: &parts::FunctionTemplate) -> Option<Unplaced> {
    let (symbol, pins) = template_symbol(prj, f)?;
    let title = [f.kind.title(), &pins.join("-"), f.description.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
    Some(Unplaced { tag: tag.to_string(), symbol, label: String::new(), pins, title, id: 0 })
}

/// The functions the project keeps unplaced with their data ([`Project::unplaced_functions`]).
pub fn stored(prj: &Project) -> Vec<Unplaced> {
    let one = |s: &crate::model::SymbolInst| {
        let def = prj.symbol(&s.sym)?;
        // A terminal is told by its designation, its connection points have none.
        let named = if s.func(&def) == crate::symbols::Func::Terminal { s.label.clone() } else { s.pins.join("-") };
        let title = [openecraft_i18n::tr(def.name), &named, prj.function_of(s).function_text.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
        Some(Unplaced { tag: s.tag.clone(), symbol: def.key, label: s.label.clone(), pins: s.pins.clone(), title, id: s.id })
    };
    prj.unplaced_functions().filter_map(one).collect()
}

/// Kind and connection points of the functions kept unplaced, by device: they stand for a template of its parts.
fn kept_pins(prj: &Project) -> HashMap<&str, Vec<(FnKind, Vec<String>)>> {
    let mut out: HashMap<&str, Vec<_>> = HashMap::new();
    for s in prj.unplaced_functions() {
        if let Some(kind) = parts::kind_of_symbol(&s.sym) {
            out.entry(s.tag.as_str()).or_default().push((kind, s.pins.clone()));
        }
    }
    out
}

/// Whether a function kept unplaced stands for the template `f` of the device `tag`; each stands for one.
fn is_kept(kept: &mut HashMap<&str, Vec<(FnKind, Vec<String>)>>, tag: &str, f: &parts::FunctionTemplate) -> bool {
    let Some(list) = kept.get_mut(tag) else { return false };
    let pins = f.pin_list();
    list.iter().position(|(kind, own)| *kind == f.kind && *own == pins).map(|i| list.swap_remove(i)).is_some()
}

/// The pins of the definitions of the plugs that no symbol shows, each with the symbol of its side.
pub fn plug_pins(prj: &Project) -> Vec<Unplaced> {
    let mut out = Vec::new();
    for tag in prj.plugs.iter().filter(|(_, d)| d.definition.is_some()).map(|(t, _)| t) {
        for (label, kind) in crate::plugs::open_pins(prj, tag) {
            let symbol = crate::plugs::pin_symbol(kind);
            let title = format!("{} {label}", prj.symbol(symbol).map(|d| openecraft_i18n::tr(d.name)).unwrap_or_default());
            out.push(Unplaced { tag: tag.clone(), symbol, label, pins: Vec::new(), title, id: 0 });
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
            Unplaced { tag: String::new(), symbol, label: p.name.clone(), pins: Vec::new(), title, id: 0 }
        })
        .collect()
}

/// The devices of the project no symbol stands for (`idx`: the index of `prj`), in the order of
/// their tags: planned ones and those whose symbols were deleted or taken off their pages
/// ([`Project::unplaced_functions`]). A device an inactive option holds has its symbols there; a cable
/// or a harness is no device to place.
pub fn devices<'a>(prj: &'a Project, idx: &Index) -> Vec<&'a String> {
    let known = prj.devices.keys().chain(prj.unplaced_functions().map(|s| &s.tag));
    let mut out: Vec<&String> = known.filter(|t| !t.trim().is_empty() && !idx.devices.contains_key(*t)).collect();
    if out.is_empty() {
        return out;
    }
    // The index leaves out the symbols of pages that are not analysed.
    let on_pages = prj.pages.iter().flat_map(|p| &p.symbols);
    let kept: HashSet<u64> = prj.unplaced_functions().map(|s| s.id).collect();
    let switched_off = prj.switched_off().flat_map(|i| i.symbols()).filter(|s| !kept.contains(&s.id));
    let drawn: HashSet<&str> = on_pages.chain(switched_off).map(|s| s.tag.as_str()).collect();
    out.retain(|t| !drawn.contains(t.as_str()) && prj.cable(t).is_none() && !prj.harnesses.iter().any(|h| h.tag == **t));
    out.sort_by(|a, b| natural_cmp(a, b).then_with(|| a.cmp(b)));
    out.dedup();
    out
}

/// The devices a list of all devices shows: those of the index and those without a symbol, in the order of their tags.
pub fn all_devices<'a>(prj: &'a Project, idx: &'a Index) -> Vec<&'a String> {
    let mut tags = idx.sorted_tags();
    let unplaced = devices(prj, idx);
    if !unplaced.is_empty() {
        tags.extend(unplaced);
        tags.sort_by(|a, b| natural_cmp(a, b).then_with(|| a.cmp(b)));
    }
    tags
}

/// The functions of the device `tag` to place: those kept with their data, then those of its parts that no symbol uses,
/// in the order of the parts and their templates; those of a strip, a plug or a card have their own places.
pub fn open_functions(prj: &Project, db: Option<&PartsDb>, tag: &str) -> Vec<Unplaced> {
    let kept = stored(prj).into_iter().filter(|u| u.tag == tag);
    kept.chain(open_function_templates(prj, db, tag).into_iter().map(|(_, u)| u)).collect()
}

/// The functions of the parts in [`open_functions`] with the numbers of their templates among those of the parts.
pub fn open_function_templates(prj: &Project, db: Option<&PartsDb>, tag: &str) -> Vec<(u32, Unplaced)> {
    let mut kept = kept_pins(prj);
    let open = parts::open_templates(prj, db, tag).into_iter().filter(|(_, t)| !has_own_numbering(t.kind) && !is_kept(&mut kept, tag, t));
    open.filter_map(|(n, t)| of_template(prj, tag, &t).map(|u| (n, u))).collect()
}

/// Most devices one call of [`create_devices`] makes.
pub const MAX_NEW: u32 = 1000;

/// Devices to create without a symbol.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewDevices {
    /// The tag of the first one; the next ones count its number on.
    pub first: String,
    pub count: u32,
    pub description: String,
    /// The number of the main part of each; empty: none.
    pub part: String,
}

/// The tags of `count` new devices from `tag` on: its last number is counted on and keeps its
/// leading zeros (`-K08`, `-K09`, `-K10`). An error when a tag is not valid or used already.
pub fn new_tags(prj: &Project, tag: &str, count: u32) -> Result<Vec<String>, String> {
    let tag = tag.trim();
    if !(1..=MAX_NEW).contains(&count) {
        return Err(tr_fmt!("The number of devices must be between 1 and {}", MAX_NEW));
    }
    let digits = tag.len() - tag.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (name, number) = tag.split_at(tag.len() - digits);
    let tags: Vec<String> = if count == 1 {
        vec![tag.to_string()]
    } else {
        let first: u32 = number.parse().map_err(|_| tr_fmt!("{} has no number at its end to count on", tag))?;
        let last = first.checked_add(count - 1).ok_or_else(|| tr_fmt!("{} has no number at its end to count on", tag))?;
        (first..=last).map(|n| format!("{name}{n:0digits$}")).collect()
    };
    let used: HashSet<&str> = prj.tags_in_use().collect();
    for t in &tags {
        crate::ops::check_tag_in(&prj.structures.notation, t)?;
        if used.contains(t.as_str()) {
            return Err(tr_fmt!("Device {} already exists", t));
        }
    }
    Ok(tags)
}

/// The tag the next new device with the part `number` gets in `structure`: by the letters of the
/// symbol the part is placed with (`K` without one).
pub fn next_tag(prj: &Project, db: Option<&PartsDb>, structure: &str, number: &str) -> String {
    let part = parts::find_part(prj, db, number);
    let symbol = part.as_deref().and_then(|p| prj.symbol(&p.symbol).or_else(|| part_symbol(p).and_then(|(key, _)| prj.symbol(key))));
    let letter = symbol.map(|d| crate::letter_codes::letter(prj, &d)).filter(|l| !l.is_empty()).unwrap_or_else(|| "K".into());
    prj.preview_device_tag(None, structure, &letter, &Default::default())
}

/// Creates devices without a symbol, each with its description and its main part (with `required`,
/// the part's required accessories too), to be placed later. Gives their tags; on an error nothing
/// is created.
pub fn create_devices(prj: &mut Project, db: &PartsDb, new: &NewDevices, required: bool) -> Result<Vec<String>, String> {
    let tags = new_tags(prj, &new.first, new.count)?;
    let number = new.part.trim();
    match parts::find_part(prj, Some(db), number) {
        None if !number.is_empty() => return Err(tr_fmt!("Unknown part: {}", number)),
        Some(p) if p.accessory => return Err(tr_fmt!("{} is an accessory: add it to a part of the device", number)),
        _ => {}
    }
    for tag in &tags {
        prj.devices.entry(tag.clone()).or_default().description = new.description.trim().to_string();
        if !number.is_empty() {
            parts::select_part(prj, db, tag, number, required)?;
        }
    }
    Ok(tags)
}

#[cfg(test)]
mod tests;
