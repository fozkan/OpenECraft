//! Gives the built-in symbols that have no item number yet one and appends them to
//! `src/item_schemes/symbols.tsv`; numbers given before are never changed:
//!
//!     cargo run -p openecraft-model --example number_items
//!
//! A symbol's number is the number of the function definition it is filed under (its
//! default definition, or the one of `FILED` for a symbol whose default does not fit it),
//! the symbol and the variant `A`. A national symbol takes the number of the IEC symbol it is drawn like,
//! an NFPA symbol the number of its IEC twin (`nfpa_no` and `no`, or the default symbol of
//! its definition with as many connection points), each the first in its set; every other
//! symbol takes the lowest symbol number no set uses under its definition yet.

use openecraft_model::item_number::ItemNumber;
use openecraft_model::item_schemes::{symbol_set, SYMBOLS_TSV};
use openecraft_model::model::Project;
use openecraft_model::symbols::{self, SymbolDef};
use openecraft_model::functions;
use std::collections::{BTreeMap, BTreeSet};

/// Symbols whose default definition is not what they stand for (`fn.generic`, or the first
/// definition of their kind), filed under the definition of what they stand for, so that they lie in their trade and category (the test `symbols_lie_in_their_trade`
/// of `item_schemes` names a new one that needs a line here).
const FILED: &[(&str, &str)] = &[
    ("inst_socket", "fn.socket"),
    ("inst_socket3", "fn.socket"),
    ("inst_socket_switched", "fn.socket"),
    ("inst_socket_ip44", "fn.socket"),
    ("inst_socket_cee", "fn.socket"),
    ("inst_socket_outlet", "fn.socket"),
    ("inst_data", "fn.socket"),
    ("inst_aerial", "fn.socket"),
    ("inst_switch_inter", "fn.installation_switch"),
    ("inst_switch_series", "fn.installation_switch"),
    ("inst_switch_blind", "fn.installation_switch"),
    ("inst_wall_light", "fn.lighting_outlet"),
    ("inst_downlight", "fn.lighting_outlet"),
    ("inst_spot", "fn.lighting_outlet"),
    ("inst_emergency", "fn.lighting_outlet"),
    ("inst_heater", "fn.heater"),
    ("inst_connection", "fn.junction_box"),
    ("jbox", "fn.installation_device"),
    ("jbox3", "fn.installation_device"),
    ("conn_box", "fn.installation_device"),
    ("conn_box3", "fn.installation_device"),
    ("inst_thermostat", "fn.installation_device"),
    ("inst_motor", "fn.installation_device"),
    ("inst_fan", "fn.installation_device"),
    ("inst_intercom", "fn.installation_device"),
    ("inst_bell", "fn.installation_device"),
    ("inst_smoke", "fn.installation_device"),
    ("inst_contact", "fn.installation_device"),
    ("sl_disc", "fn.main_switch"),
    ("sl_mps", "fn.motor_protection"),
    ("sl_ol", "fn.overload"),
    ("nfpa_estop", "fn.estop"),
    ("nfpa_foot_no", "fn.pb_no"),
    ("nfpa_fs_no", "fn.level_switch"),
    ("nfpa_ps_no", "fn.pressure_switch"),
    ("nfpa_ts_no", "fn.temperature_switch"),
    ("nfpa_flow_no", "fn.level_switch"),
    ("nfpa_prox_no", "fn.proximity"),
    ("nfpa_xfmr", "fn.transformer"),
    ("nfpa_horn", "fn.horn"),
    ("nfpa_cb1", "fn.cb1"),
    ("fl_valve32", "fn.directional_valve"),
    ("fl_check", "fn.fluid_component"),
    ("fl_relief", "fn.fluid_component"),
    ("fl_flow_valve", "fn.fluid_component"),
    ("fl_frl", "fn.fluid_component"),
    ("fl_accumulator", "fn.fluid_component"),
    ("fl_hyd_motor", "fn.fluid_component"),
    ("fl_cooler", "fn.fluid_component"),
    ("counter_1stage", "fn.coil"),
    ("counter_2stage", "fn.coil"),
];

fn main() {
    let prj = Project::default();
    let mut numbers: BTreeMap<String, ItemNumber> = SYMBOLS_TSV.lines().filter_map(|l| l.split_once('\t')).filter_map(|(k, n)| Some((k.to_string(), ItemNumber::parse(n)?))).collect();
    let mut taken: BTreeSet<(&str, ItemNumber)> = BTreeSet::new();
    for d in symbols::library() {
        if let Some(n) = numbers.get(d.key) {
            taken.insert((symbol_set(d.category), n.clone()));
        }
    }
    let definition = |d: &SymbolDef| {
        let key = symbols::iec_equivalent(d.key).unwrap_or(d.key);
        let filed = FILED.iter().find(|(k, _)| *k == key).map(|(_, f)| functions::builtin_def(f).expect("FILED names built-in definitions"));
        let def = filed.unwrap_or_else(|| functions::default_for_symbol(&prj, key));
        (def, ItemNumber::parse(functions::number(&def.key).expect("every built-in definition has a number")).unwrap())
    };
    let (iec, others): (Vec<&SymbolDef>, Vec<&SymbolDef>) = symbols::library().iter().partition(|d| symbol_set(d.category) == "iec");
    let mut added = Vec::new();
    for d in iec.into_iter().chain(others) {
        if numbers.contains_key(d.key) {
            continue;
        }
        let set = symbol_set(d.category);
        let (def, base) = definition(d);
        let twin = symbols::iec_equivalent(d.key).map(str::to_string).or_else(|| {
            (set == "nfpa").then(|| {
                let stripped = d.key.trim_start_matches("nfpa_");
                [stripped, def.symbol.as_str()].into_iter().find(|k| symbols::builtin(k).is_some_and(|t| symbol_set(t.category) == "iec" && t.pins.len() == d.pins.len() && definition(t).0.key == def.key)).map(str::to_string)
            })?
        });
        let number = twin.and_then(|t| numbers.get(&t).cloned()).filter(|n| !taken.contains(&(set, n.clone()))).unwrap_or_else(|| {
            (1..).map(|i| base.child(i.to_string()).child("A")).find(|n| !taken.iter().any(|(_, t)| t == n)).unwrap()
        });
        taken.insert((set, number.clone()));
        numbers.insert(d.key.to_string(), number.clone());
        added.push((d.key, number));
    }
    // Keep the order of the library for the new lines.
    let order: BTreeMap<&str, usize> = symbols::library().iter().enumerate().map(|(i, d)| (d.key, i)).collect();
    added.sort_by_key(|(k, _)| order[k]);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/item_schemes/symbols.tsv");
    let mut text = SYMBOLS_TSV.to_string();
    for (key, number) in &added {
        text.push_str(&format!("{key}\t{number}\n"));
    }
    std::fs::write(&path, text).unwrap();
    println!("{} symbols numbered, {} in all", added.len(), numbers.len());
}
