//! Parts management in the application: re-exports the shared part model of the
//! `openecraft-parts` library and adds everything that needs a project (project
//! parts, device functions, function template usage).

use crate::model::Project;
use crate::symbols::{self, Func};
pub use crate::model::part_symbols::{add_part, check_function_symbol, copy_symbols, function_symbol, function_symbols, part_symbol_as, rename_symbols, symbol_users, take_symbols, use_symbols, Mismatch, SymbolUser};
pub use openecraft_parts::*;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

mod lists;
pub use lists::*;

/// The built-in catalog, built once (reports look up wiring material in it).
pub fn catalog() -> &'static [Part] {
    static CATALOG: OnceLock<Vec<Part>> = OnceLock::new();
    CATALOG.get_or_init(default_catalog)
}

/// Function kind represented by a library symbol (the symbols of the national sets
/// as the IEC symbols they are drawn like): the one its shipped file names.
pub fn kind_of_symbol(key: &str) -> Option<FnKind> {
    symbols::iec_kind(symbols::iec_equivalent(key).unwrap_or(key))
}

// ---------------------------------------------------------------------- project

/// Takes a part imported again into the project's copy of it: what the import brings
/// (description, size, technical and mounting data, models, picture, connection
/// points, components, EPLAN representations, source data) replaces the copy's; what
/// it lacks (a CSV file has no models) stays. Returns false if the project has no copy.
pub fn refresh_in_project(prj: &mut Project, new: &Part) -> bool {
    let Some(old) = prj.parts.iter_mut().find(|p| p.number == new.number) else { return false };
    let text = |old: &mut String, new: &String| {
        if !new.is_empty() {
            old.clone_from(new);
        }
    };
    text(&mut old.description, &new.description);
    old.descriptions.extend(new.descriptions.clone());
    old.notes.extend(new.notes.clone());
    text(&mut old.tech_data, &new.tech_data);
    text(&mut old.picture, &new.picture);
    text(&mut old.eplan_macro, &new.eplan_macro);
    text(&mut old.licence, &new.licence);
    text(&mut old.erp_number, &new.erp_number);
    text(&mut old.pdm_number, &new.pdm_number);
    if !new.class.is_empty() {
        old.class.clone_from(&new.class);
    }
    if new.width > 0.0 && new.height > 0.0 {
        (old.width, old.height, old.depth) = (new.width, new.height, new.depth);
    }
    if !new.mounting_data.is_empty() {
        old.mounting_data.clone_from(&new.mounting_data);
    }
    if new.model_2d.is_some() {
        old.model_2d.clone_from(&new.model_2d);
    }
    if new.model_3d.is_some() {
        old.model_3d.clone_from(&new.model_3d);
    }
    if new.photometry.is_some() {
        old.photometry.clone_from(&new.photometry);
    }
    if new.source_data.is_some() {
        old.source_data.clone_from(&new.source_data);
    }
    if new.is_accessory_list() {
        old.accessory_list = new.accessory_list;
    }
    if !new.connection_points.is_empty() {
        old.connection_points.clone_from(&new.connection_points);
    }
    if !new.components.is_empty() {
        old.components.clone_from(&new.components);
    }
    if new.native_macro.is_some() {
        old.native_macro.clone_from(&new.native_macro);
    }
    if new.has_eplan_representations() {
        old.eplan_variants.clone_from(&new.eplan_variants);
    } else {
        // Diagnostics alone (a missing 3D macro) keep the representations of before.
        for note in &new.eplan_variants {
            if !old.eplan_variants.contains(note) {
                old.eplan_variants.push(note.clone());
            }
        }
    }
    old.eplan_choices = old.eplan_choices.over(&new.eplan_choices);
    old.drop_removed_eplan_variants();
    true
}

/// Takes a part of a catalog read with an import scheme (roadmap F13.14) into the project's copy of it: every value
/// the catalog has goes over the copy's ([`merge::merge`]), the product group only where the scheme gives the class
/// one. Returns false if the project has no copy.
pub fn refresh_from_catalog(prj: &mut Project, new: &Part, scheme: Option<&parts_import::PartsImportScheme>, tree: Option<&classes::ClassTree>) -> bool {
    let Some(own) = part_to_edit(prj, &new.number) else { return false };
    *own = merge::merge(own, new);
    if !new.class.is_empty() {
        parts_import::assign_class(own, new.class.clone(), tree, scheme);
    }
    true
}

/// Copies a part from the database (or the built-in catalog) into the project parts
/// (if not there yet).
pub fn ensure_in_project(prj: &mut Project, db: &PartsDb, number: &str) {
    ensure_with(prj, db, number, &mut Vec::new());
}

fn ensure_with(prj: &mut Project, db: &PartsDb, number: &str, seen: &mut Vec<String>) {
    if seen.iter().any(|n| n == number) {
        return;
    }
    seen.push(number.to_string());
    let part = match prj.parts.iter().find(|p| p.number == number) {
        Some(p) => p.clone(),
        None => {
            let Some(p) = db.get(number).or_else(|| catalog().iter().find(|p| p.number == number)).cloned() else { return };
            add_part(prj, p.clone());
            // Accessories come along so the BOM can resolve them later.
            for acc in &p.accessories {
                if !prj.parts.iter().any(|x| &x.number == acc) {
                    if let Some(a) = db.get(acc) {
                        add_part(prj, a.clone());
                    }
                }
            }
            p
        }
    };
    // So do its accessory lists with their accessories (roadmap F13.4), also one the part got later.
    let lists: Vec<String> = part.accessories.iter().filter(|n| lookup(prj, Some(db), n).is_some_and(Part::is_accessory_list)).cloned().collect();
    for n in lists {
        ensure_with(prj, db, &n, seen);
    }
    // So do the parts of an assembly, nested ones too, also of a part already there (a part
    // met before ends a cycle).
    for c in &part.components {
        ensure_with(prj, db, &c.number, seen);
    }
    // A variant that takes fields from its base needs it (roadmap 2.22).
    if part.inherits() {
        ensure_with(prj, db, &part.variant_of, seen);
    }
    // The base and the variants chosen by rule come together, so that the rules can be followed
    // where the database is not at hand (roadmap 4.4).
    if has_rule(&part) {
        ensure_with(prj, db, &part.variant_of, seen);
    }
    for v in db.summaries().iter().filter(|v| v.variant_of == number) {
        if has_rule(db.whole(v)) {
            ensure_with(prj, db, &v.number, seen);
        }
    }
}

/// Whether `part` is a variant chosen by rule (roadmap 4.4).
fn has_rule(part: &Part) -> bool {
    !part.variant_of.is_empty() && !part.variant_rule.trim().is_empty()
}

/// Adds `count` units of a part to a device; the part is copied from the database
/// into the project parts.
pub fn add_to_device(prj: &mut Project, db: &PartsDb, tag: &str, number: &str, count: u32) {
    ensure_in_project(prj, db, number);
    let dev = prj.devices.entry(tag.to_string()).or_default();
    match dev.parts.iter_mut().find(|r| r.number == number && !r.total && r.of_device()) {
        Some(r) => r.count = r.count.saturating_add(count),
        None => {
            dev.add_part(PartRef { number: number.into(), count, total:false, ..Default::default() });
        }
    }
    // The new row gets its id and role now (roadmap 2.22).
    prj.settle_part_refs();
}

/// Keep the primary assignment and its function bindings with a changed physical part.
pub fn replace_device_part(prj:&mut Project,tag:&str,old:&str,new:&str) {
    if tag.is_empty() || old.is_empty() || old==new {return;}
    let Some(device)=prj.devices.get_mut(tag) else {return;};
    let mut changed=false;
    for part in device.parts.iter_mut().filter(|p|p.number==old && !p.total) {part.number=new.into();changed=true;}
    if !changed {return;}
    for symbol in prj.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| s.tag == tag)).flat_map(|p|&mut p.symbols).filter(|s|s.tag==tag) {
        if symbol.values.get("function.part_number").is_some_and(|n|n==old) {symbol.values.insert("function.part_number".into(),new.into());}
    }
}

/// Replaces the part `old` assigned to device `tag` by `new`: the rows of `old` keep their place,
/// quantity and counting mode, the functions bound to `old` follow, the connection point
/// designations stay. A row of `new` already there gets the quantity of the replaced one added.
/// The part is copied into the project; with `required`, its required accessories come with it (roadmap 2.22).
pub fn replace_part(prj: &mut Project, db: &PartsDb, tag: &str, old: &str, new: &str, required: bool) -> Result<(), String> {
    let part = find_part(prj, Some(db), new).map(Cow::into_owned).ok_or_else(|| openecraft_i18n::tr_fmt!("Unknown part: {}", new))?;
    if !prj.devices.get(tag).is_some_and(|d| d.parts.iter().any(|r| r.number == old)) {
        return Err(openecraft_i18n::tr_fmt!("{} has no part {}", tag, old));
    }
    if old == new {
        return Ok(());
    }
    if part.accessory && !find_part(prj, Some(db), old).is_some_and(|p| p.accessory) {
        return Err(openecraft_i18n::tr_fmt!("{} is an accessory: add it to a part of the device", new));
    }
    refuse_list(&part)?;
    replace_rows(prj, db, tag, old, &part, |r| r.number == old, required);
    Ok(())
}

/// Replaces the part of the row `id` of device `tag` by `new`, as [`replace_part`] does for the
/// rows of a part number: the row keeps its id, place, quantity and accessories (roadmap 2.22).
pub fn replace_row(prj: &mut Project, db: &PartsDb, tag: &str, id: u64, new: &str, required: bool) -> Result<(), String> {
    let part = find_part(prj, Some(db), new).map(Cow::into_owned).ok_or_else(|| openecraft_i18n::tr_fmt!("Unknown part: {}", new))?;
    let old = prj.devices.get(tag).and_then(|d| d.parts.iter().find(|r| r.id == id && id != 0)).map(|r| r.number.clone());
    let old = old.ok_or_else(|| openecraft_i18n::tr_fmt!("{} has no part {}", tag, id))?;
    if old == new {
        return Ok(());
    }
    if part.accessory && !find_part(prj, Some(db), &old).is_some_and(|p| p.accessory) {
        return Err(openecraft_i18n::tr_fmt!("{} is an accessory: add it to a part of the device", new));
    }
    refuse_list(&part)?;
    replace_rows(prj, db, tag, &old, &part, |r| r.id == id, required);
    Ok(())
}

/// Gives the rows `hit` of device `tag` the part `part` in place of `old`; a row of the part there
/// already takes the quantity of a replaced one, with its accessories and its main role. With `required`, each
/// replaced row gets the required accessories of the part it lacks.
fn replace_rows(prj: &mut Project, db: &PartsDb, tag: &str, old: &str, part: &Part, hit: impl Fn(&PartRef) -> bool, required: bool) {
    let new = part.number.as_str();
    ensure_in_project(prj, db, new);
    let dev = prj.devices.get_mut(tag).expect("checked above");
    let mut rows: Vec<PartRef> = Vec::with_capacity(dev.parts.len());
    let (mut joined, mut replaced) = (BTreeMap::new(), Vec::new());
    for mut r in std::mem::take(&mut dev.parts) {
        let is = hit(&r);
        if is {
            r.number = new.into();
            // A part that is no accessory accompanies no other row.
            if !part.accessory && r.role == PartRole::Accessory {
                (r.role, r.accessory_of) = (PartRole::Further, 0);
            }
        }
        match rows.iter_mut().find(|x| x.number == r.number && x.total == r.total && x.of_device() && r.of_device()) {
            Some(x) => {
                x.count = x.count.saturating_add(r.count);
                if r.id != 0 {
                    joined.insert(r.id, x.id);
                }
                if r.role == PartRole::Main {
                    x.role = PartRole::Main;
                }
                if is {
                    replaced.push(x.id);
                }
            }
            None => {
                if is {
                    replaced.push(r.id);
                }
                rows.push(r);
            }
        }
    }
    for r in rows.iter_mut() {
        if let Some(id) = joined.get(&r.accessory_of) {
            r.accessory_of = *id;
        }
    }
    dev.parts = rows;
    if !dev.parts.iter().any(|r| r.number == old) {
        // The binding is function data: a further placement holds none.
        for f in prj.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| s.tag == tag)).flat_map(|p| &mut p.symbols).filter(|f| f.tag == tag && !f.is_placement()) {
            if f.values.get("function.part_number").is_some_and(|n| n == old) {
                f.values.insert("function.part_number".into(), new.into());
            }
        }
    }
    // The required accessories of the new part come with it, as when it is selected (roadmap 2.22).
    if required && !part.accessory {
        for holder in replaced.into_iter().filter(|id| *id != 0) {
            add_required_accessories(prj, db, tag, Some(holder));
        }
    }
}

pub fn excluded_from_bom(prj:&Project,tag:&str)->bool {
    prj.device_own(tag,"device.exclude_from_bom").is_some_and(|v|v.eq_ignore_ascii_case("true"))
}

pub fn is_material_device(prj:&Project,tag:&str,data:&crate::model::DeviceData)->bool {
    data.parts.iter().any(|p|p.total)
        || prj.device_own(tag,"device.material_owner").is_some()
        || excluded_from_bom(prj,tag)
}

/// Every channel of a physical card shares its one BOM entry.
pub fn assign_placed_part(prj: &mut Project, db: &PartsDb, sym: &str, tag: &str, number: &str) {
    if prj.symbol(sym).is_some_and(|d| d.plc_channel.is_some())
        && prj.devices.get(tag).is_some_and(|d| d.parts.iter().any(|r| r.number == number)) {
        return;
    }
    add_to_device(prj, db, tag, number, 1);
}

/// Refuses `part` as the part of a terminal when it is none: an accessory, a part with other functions only, and one
/// without function templates that its product group or a terminal part names as something else (an end bracket, an end
/// plate, a jumper). Other parts without templates are taken: many imported terminals have none.
pub fn refuse_no_terminal(prj: &Project, part: &Part) -> Result<(), String> {
    let other = if part.functions.is_empty() { !group_may_hold_terminals(part) || goes_with_terminals(prj, &part.number) } else { !part.functions.iter().any(|f| f.kind == FnKind::Terminal) };
    match part.accessory || other {
        true => Err(openecraft_i18n::tr_fmt!("{} is not a terminal part", part.number)),
        false => Ok(()),
    }
}

/// Whether the product groups of `part` leave open that it is a terminal: a group that is unknown, general or that of
/// terminals, plugs or connections, and no subgroup of what goes with terminals.
fn group_may_hold_terminals(part: &Part) -> bool {
    let c = productgroups::classify(part);
    let own = ["End bracket", "Jumper", "Terminal busbar"].iter().any(|n| part.subgroup.trim().eq_ignore_ascii_case(n));
    // Rails, end clamps, labels, cross-connectors, covers, partitions, tools and accessories.
    let beside = matches!(c.subgroup, 5..=14 | 16..=18 | 136 | 140..=142 | 219);
    matches!(c.group, 0 | 1 | 3 | 4 | 16 | 17 | 37 | 100 | 113 | 121 | 129 | 130) && !own && !beside
}

/// Whether the tech data of a terminal part names `number` as what is mounted with it.
fn goes_with_terminals(prj: &Project, number: &str) -> bool {
    let names = |p: &Part| ["End bracket", "End plate", "Jumper", "Saddle jumper", "Busbar"].iter().filter_map(|k| p.tech_value(k)).any(|v| v.split(',').any(|n| n.trim() == number));
    prj.parts.iter().chain(catalog()).any(names)
}

/// The row of device `tag` that is a part `number` of its own, no accessory of another.
pub fn main_row(prj: &Project, tag: &str, number: &str) -> Option<u64> {
    prj.devices.get(tag)?.parts.iter().find(|r| r.number == number && !r.total && r.role != PartRole::Accessory).map(|r| r.id)
}

/// Assigns a picked part and retains the placed function's explicit selection. A part the device did not
/// have brings its required accessories, unless the project turned that off (roadmap F13.4).
pub fn assign_placed_function_part(prj: &mut Project, db: &PartsDb, page: usize, id: u64, number: &str) -> bool {
    let Some(s) = prj.pages.get(page).filter(|p| prj.page_editable(p)).and_then(|p| p.symbols.iter().find(|s| s.id == id && !s.tag.is_empty())) else { return false };
    let (key, tag) = (s.sym.clone(), s.tag.clone());
    let had = main_row(prj, &tag, number).is_some();
    assign_placed_part(prj, db, &key, &tag, number);
    if !had {
        bring_required(prj, db, &tag, number);
    }
    let s = prj.pages[page].symbols.iter_mut().find(|s| s.id == id).unwrap();
    s.values.insert("function.part_number".into(), number.into());
    true
}

/// A channel can be placed directly from the symbol library. Recover its physical
/// article only if one catalog part owns all the imported PLC variants on the tag.
pub fn link_unassigned_plc_parts(prj: &mut Project, db: &PartsDb, only_tag: Option<&str>) {
    for (tag, number) in unassigned_plc_links(prj, db, only_tag) {
        add_to_device(prj, db, &tag, &number, 1);
        // Only a card placed now gets its accessories, not those of a project that is opened.
        if only_tag.is_some() {
            bring_required(prj, db, &tag, &number);
        }
    }
}

/// The links [`link_unassigned_plc_parts`] would make: the tags and the part number each gets.
pub fn unassigned_plc_links(prj: &Project, db: &PartsDb, only_tag: Option<&str>) -> Vec<(String, String)> {
    let mut channels: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for s in prj.pages.iter().flat_map(|p| &p.symbols) {
        if s.tag.is_empty()
            || only_tag.is_some_and(|tag| tag != s.tag)
            || !s.sym.starts_with("user:ema:")
            || prj.devices.get(&s.tag).is_some_and(|d| !d.parts.is_empty())
        {
            continue;
        }
        if prj.symbol(&s.sym).is_some_and(|d| d.plc_channel.is_some()) {
            channels.entry(&s.tag).or_default().insert(s.library_key());
        }
    }
    if channels.is_empty() {
        return Vec::new();
    }
    let mut owners: BTreeMap<&str, BTreeSet<&str>> = channels.values().flatten().map(|key| (*key, BTreeSet::new())).collect();
    // The symbol keys of the representations are in the summaries: no part is read.
    for p in prj.parts.iter().chain(db.summaries()) {
        for variant in &p.eplan_variants {
            if let Some(set) = variant["symbol"]["key"].as_str().and_then(|key| owners.get_mut(key)) {
                set.insert(&p.number);
            }
        }
    }
    let mut links = Vec::new();
    for (tag, keys) in channels {
        let mut keys = keys.into_iter();
        let Some(parts) = keys.next().and_then(|k| owners.get(k)) else { continue };
        let mut candidates = parts.clone();
        for key in keys {
            candidates.retain(|p| owners.get(key).is_some_and(|set| set.contains(p)));
        }
        if let Some(number) = candidates.first().filter(|_| candidates.len() == 1) {
            links.push((tag.to_owned(), (*number).to_owned()));
        }
    }
    links
}

/// Resolves a part: project parts first, then the database.
pub fn lookup<'a>(prj: &'a Project, db: Option<&'a PartsDb>, number: &str) -> Option<&'a Part> {
    prj.parts.iter().find(|p| p.number == number).or_else(|| db.and_then(|d| d.get(number)))
}

/// The parts of the project followed by those of the built-in catalog it does not have.
pub fn local_parts(prj: Option<&Project>) -> Vec<&Part> {
    let own = prj.map_or(&[][..], |p| p.parts.as_slice());
    own.iter().chain(catalog().iter().filter(|c| !own.iter().any(|p| p.number == c.number))).collect()
}

/// Up to `n` parts of the project and the built-in catalog whose number, type or
/// description is like `text` (an unknown part number), best first.
pub fn similar<'a>(prj: Option<&'a Project>, text: &str, n: usize) -> Vec<&'a Part> {
    let squash = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let whole = squash(text);
    let words: Vec<String> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 1).map(str::to_lowercase).collect();
    let mut scored: Vec<(usize, &Part)> = local_parts(prj)
        .into_iter()
        .filter_map(|p| {
            let hay = format!("{} {} {}", p.number, p.type_number, p.description).to_lowercase();
            let number = squash(&p.number);
            let close = !whole.is_empty() && (number.contains(&whole) || whole.contains(&number));
            let score = words.iter().filter(|w| hay.contains(w.as_str())).count() + if close { 2 } else { 0 };
            (score > 0).then_some((score, p))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.number.cmp(&b.1.number)));
    scored.into_iter().take(n).map(|(_, p)| p).collect()
}

/// Group choices with project entries taking precedence over the supplied database,
/// or the built-in catalog when no database is supplied.
pub fn group_choices<'a>(project_parts: &'a [Part], db: Option<&'a PartsDb>, group: &str) -> Vec<&'a Part> {
    let mut choices=BTreeMap::new();
    for part in project_parts {
        choices.entry(part.number.as_str()).or_insert(part);
    }
    match db {
        // The parts of the group only are read (a database reads its parts when they are used).
        Some(db)=>for part in db.summaries().iter().filter(|p|p.group==group) {
            choices.entry(part.number.as_str()).or_insert_with(||db.whole(part));
        },
        None=>for part in catalog() {
            choices.entry(part.number.as_str()).or_insert(part);
        },
    }
    choices.into_values().filter(|p|p.group==group).collect()
}

/// A part of the project that is not as in the database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartChange {
    pub number: String,
    /// The fields that differ; empty for a part devices name that the project has no data of.
    pub fields: Vec<openecraft_parts::compare::Difference>,
    /// The project has no data of the part: it comes from the database whole.
    pub missing: bool,
}

/// The project parts compared with a database ([`compare_with_db`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartsComparison {
    pub changes: Vec<PartChange>,
    /// Project parts the database does not have.
    pub only_in_project: Vec<String>,
}

/// Compares the parts of the project with those of the database, both in natural order of their numbers. A symbol the
/// project has under another key than the database ([`take_symbols`]) is no difference.
pub fn compare_with_db(prj: &Project, db: &PartsDb) -> PartsComparison {
    let mut out = PartsComparison::default();
    // Where the symbols of the parts are tried out.
    let mut trial: Option<Project> = None;
    for p in &prj.parts {
        let Some(src) = db.get(&p.number) else {
            out.only_in_project.push(p.number.clone());
            continue;
        };
        if p == src {
            continue;
        }
        let mut new = src.clone();
        if !new.symbols.is_empty() {
            let _ = take_symbols(trial.get_or_insert_with(|| prj.clone()), &mut new, None);
        }
        let fields = openecraft_parts::compare::differences(p, &new);
        if !fields.is_empty() {
            out.changes.push(PartChange { number: p.number.clone(), fields, missing: false });
        }
    }
    let own: HashSet<&str> = prj.parts.iter().map(|p| p.number.as_str()).collect();
    let named: BTreeSet<&str> = prj.devices.values().flat_map(|d| d.parts.iter().map(|r| r.number.as_str())).collect();
    for number in named.into_iter().filter(|n| !own.contains(n) && db.get(n).is_some()) {
        out.changes.push(PartChange { number: number.to_string(), fields: Vec::new(), missing: true });
    }
    out.changes.sort_by(|a, b| natural_cmp(&a.number, &b.number));
    out.only_in_project.sort_by(|a, b| natural_cmp(a, b));
    out
}

/// Takes from the database what `take` says of a part and a field (an empty field name: the whole part the project has
/// no data of), with the symbols and the parts that go with it. Returns the numbers of the parts that changed.
pub fn sync_with_db(prj: &mut Project, db: &PartsDb, take: impl Fn(&str, &str) -> bool) -> Vec<String> {
    let mut done = Vec::new();
    let at: HashMap<String, usize> = prj.parts.iter().enumerate().map(|(i, p)| (p.number.clone(), i)).collect();
    for change in compare_with_db(prj, db).changes {
        if change.missing {
            if take(&change.number, "") {
                ensure_in_project(prj, db, &change.number);
                done.push(change.number);
            }
            continue;
        }
        let fields: BTreeSet<String> = change.fields.into_iter().map(|f| f.field).filter(|f| take(&change.number, f)).collect();
        let (Some(&i), Some(src)) = (at.get(&change.number), db.get(&change.number)) else { continue };
        if fields.is_empty() {
            continue;
        }
        let mut new = openecraft_parts::compare::taken(&prj.parts[i], src, &fields);
        let _ = take_symbols(prj, &mut new, None);
        prj.parts[i] = new;
        done.push(change.number);
    }
    // What the parts refer to now: accessory lists, parts of an assembly, the base of a variant.
    for number in done.iter().filter(|n| at.contains_key(*n)) {
        ensure_in_project(prj, db, number);
    }
    done
}

/// Adds project parts that are unknown in the database, with copies of the symbols they name ([`copy_symbols`]) made on
/// the day `date`. Returns the number added.
pub fn transfer_project_to_db(prj: &Project, db: &mut PartsDb, date: &str) -> usize {
    let mut n = 0;
    for p in &prj.parts {
        if db.get(&p.number).is_none() {
            let mut part = p.clone();
            copy_symbols(prj, &mut part, date);
            db.push(part);
            n += 1;
        }
    }
    n
}

/// Removes the project parts nothing uses any more ([`unused`]).
pub fn purge_unused(prj: &mut Project) -> usize {
    let unused = unused(prj);
    prj.parts.retain(|p| !unused.contains(&p.number));
    unused.len()
}

/// The numbers of the project parts nothing in the project names (devices, enclosures,
/// rails, ducts, cables, the pages of its revisions, …), nor as an accessory of a part it uses.
pub fn unused(prj: &Project) -> Vec<String> {
    unused_and_shown(prj).0
}

/// The project parts nothing in the project beside its revisions names: those nothing names at
/// all ([`unused`]) and, apart from them, those only the pages of a revision name (a revision
/// shows them).
pub fn unused_and_shown(prj: &Project) -> (Vec<String>, Vec<String>) {
    // shortcut: any text of the project equal to a part number counts as a use, since the fields that name parts are spread over many types; upgrade to a list of those fields once there is one
    fn texts(v: &serde_json::Value, out: &mut std::collections::BTreeSet<String>) {
        match v {
            serde_json::Value::String(s) => {
                out.insert(s.clone());
            }
            serde_json::Value::Array(a) => a.iter().for_each(|v| texts(v, out)),
            serde_json::Value::Object(m) => m.values().for_each(|v| texts(v, out)),
            _ => {}
        }
    }
    // A project that cannot be read as JSON keeps all its parts.
    let Ok(serde_json::Value::Object(mut m)) = serde_json::to_value(prj) else { return (Vec::new(), Vec::new()) };
    // The parts themselves, and the projects of the revisions, which hold parts of their own (#1178).
    m.remove("parts");
    let mut revisions = m.remove("revisions");
    for r in revisions.iter_mut().filter_map(|r| r.as_array_mut()).flatten().filter_map(|r| r.as_object_mut()) {
        r.remove("project");
    }
    let mut used = std::collections::BTreeSet::new();
    m.values().for_each(|v| texts(v, &mut used));
    let used = with_named(prj, used);
    let mut shown = std::collections::BTreeSet::new();
    if let Some(r) = &revisions {
        texts(r, &mut shown);
    }
    let shown = with_named(prj, shown);
    let (mut unused, mut kept) = (Vec::new(), Vec::new());
    for p in prj.parts.iter().filter(|p| !used.contains(&p.number)) {
        if shown.contains(&p.number) { &mut kept } else { &mut unused }.push(p.number.clone());
    }
    (unused, kept)
}

/// `used` with what its parts name (accessories, components of an assembly, the successor, the base
/// of a variant, the variants of a base that are chosen by rule), at any depth.
fn with_named(prj: &Project, mut used: std::collections::BTreeSet<String>) -> std::collections::BTreeSet<String> {
    let mut todo: Vec<&str> = prj.parts.iter().filter(|p| used.contains(&p.number)).map(|p| p.number.as_str()).collect();
    while let Some(n) = todo.pop() {
        for p in prj.parts.iter().filter(|p| p.number == n) {
            let named = p.accessories.iter().map(String::as_str).chain(p.components.iter().map(|c| c.number.as_str())).chain((!p.successor.is_empty()).then_some(p.successor.as_str())).chain((p.inherits() || has_rule(p)).then_some(p.variant_of.as_str())).chain(prj.parts.iter().filter(|v| v.variant_of == n && has_rule(v)).map(|v| v.number.as_str()));
            for m in named {
                if used.insert(m.to_string()) {
                    todo.push(m);
                }
            }
        }
    }
    used
}

// ---------------------------------------------------------------------- accessories

/// A part from the project, the database or the built-in catalog, a variant with the fields of its
/// base filled in (roadmap 2.22, [`variant::resolve`]).
pub fn find_part<'a>(prj: &'a Project, db: Option<&'a PartsDb>, number: &str) -> Option<Cow<'a, Part>> {
    let find = |n: &str| stored_part(prj, db, n);
    find(number).map(|p| variant::resolve(p, &find))
}

/// A part as it is stored in the project, the database or the built-in catalog: a variant holds
/// only what differs from its base ([`find_part`] resolves it).
pub fn stored_part<'a>(prj: &'a Project, db: Option<&'a PartsDb>, number: &str) -> Option<&'a Part> {
    lookup(prj, db, number).or_else(|| catalog().iter().find(|p| p.number == number))
}

/// Part `number` of the project (not the database or the catalog), resolved like [`find_part`].
pub fn project_part<'a>(prj: &'a Project, number: &str) -> Option<Cow<'a, Part>> {
    let part = prj.parts.iter().find(|p| p.number == number)?;
    Some(variant::resolve(part, &|n| stored_part(prj, None, n)))
}

/// Part `number` of `parts`, a variant with the fields of its bases from `parts`, then the
/// built-in catalog (roadmap 2.22).
pub fn part_in<'a>(parts: &'a [Part], number: &str) -> Option<Cow<'a, Part>> {
    let find = |n: &str| parts.iter().find(|p| p.number == n).or_else(|| catalog().iter().find(|p| p.number == n));
    parts.iter().find(|p| p.number == number).map(|p| variant::resolve(p, &find))
}

/// The currency the prices are put out in, in capitals; empty: each part in its own.
pub fn currency(prj: &Project) -> String {
    crate::settings::resolve(prj, crate::settings::PART_CURRENCY).0.trim().to_uppercase()
}

/// `part` as the project puts it out: its texts in the project's language, inside a text made in another
/// language ([`crate::translation::Languages::versions`]) in that one, and its price in the chosen currency
/// (roadmap 4.4). For output only, never to be stored.
pub fn shown<'a>(prj: &Project, part: Cow<'a, Part>) -> Cow<'a, Part> {
    let langs = &prj.languages;
    let part = match langs.making() {
        Some((lang, limited)) => {
            // Output in one language has the texts of the others aside.
            let stored = if limited { part_in(&langs.part_texts, &part.number) } else { None };
            let texts = stored.as_deref().unwrap_or(&part);
            // Its own text wins over the dictionary.
            let text = |own: &str, all: &BTreeMap<String, String>| match text_in(all, &lang) {
                Some(t) => t.to_string(),
                None => langs.translate(text_in(all, &langs.source).unwrap_or(own), &lang),
            };
            let (description, note) = (text(&texts.description, &texts.descriptions), text(&texts.note, &texts.notes));
            Cow::Owned(Part { description, note, descriptions: BTreeMap::new(), notes: BTreeMap::new(), ..part.into_owned() })
        }
        None => part,
    };
    match part.shown(&prj.languages.source, &currency(prj)) {
        Some(p) => Cow::Owned(p),
        None => part,
    }
}

/// [`find_part`] without a database, as the project puts it out ([`shown`]).
pub fn shown_part<'a>(prj: &'a Project, number: &str) -> Option<Cow<'a, Part>> {
    find_part(prj, None, number).map(|p| shown(prj, p))
}

impl Project {
    /// The description of the part `number` as the project puts it out ([`shown`]).
    pub fn part_description(&self, number: &str) -> Option<String> {
        shown_part(self, number).map(|p| p.description.clone())
    }
}

/// Whether a part from [`shown`] has no price in the currency chosen for the project.
pub fn price_missing(prj: &Project, shown: &Part) -> bool {
    shown.price <= 0.0 && !currency(prj).is_empty()
}

/// Part `number` of the project to write its texts or prices to: one that takes fields from a base gets
/// them first, so that a value is not taken for its default (its currency would be the one of the base).
pub fn part_to_edit<'a>(prj: &'a mut Project, number: &str) -> Option<&'a mut Part> {
    let at = prj.parts.iter().position(|p| p.number == number)?;
    if prj.parts[at].inherits() {
        prj.parts[at] = project_part(prj, number)?.into_owned();
    }
    Some(&mut prj.parts[at])
}

/// Puts the `areas` of `from` on part `number` of the project ([`areas::paste`], roadmap F13.5): the areas that changed.
/// A part that takes fields from a base stays as it is stored when nothing changes.
pub fn paste_areas(prj: &mut Project, from: &Part, number: &str, areas: &[areas::Area]) -> Vec<areas::Area> {
    let Some(mut part) = project_part(prj, number).map(Cow::into_owned) else { return Vec::new() };
    let changed = areas::paste(from, &mut part, areas);
    if let Some(stored) = prj.parts.iter_mut().find(|p| p.number == number).filter(|_| !changed.is_empty()) {
        *stored = part;
    }
    changed
}

/// Copies part `number` of the project as the new part `to` with the chosen of its variants ([`variant::copies`]).
/// Gives the numbers added; None changes nothing.
pub fn copy_part(prj: &mut Project, number: &str, to: &str, variants: &[String]) -> Option<Vec<String>> {
    let find = |n: &str| prj.parts.iter().find(|p| p.number == n).cloned();
    let made = variant::copies(number, to, variants, &find, &|n| find(n).is_some())?;
    let sources: Vec<&str> = std::iter::once(number).chain(variants.iter().map(String::as_str)).collect();
    let numbers: Vec<String> = made.iter().map(|p| p.number.clone()).collect();
    prj.parts.extend(made);
    for (from, to) in sources.into_iter().zip(&numbers) {
        crate::model::unreadable::unknown::carry(prj, from, to);
    }
    Some(numbers)
}

/// Copies part `number` into the project as it is stored, a variant with its bases along the chain
/// (roadmap 2.22), each from `find` where the project lacks it. A chain that comes back to a part
/// met before ends there.
pub fn copy_with_bases(prj: &mut Project, number: &str, find: &dyn Fn(&str) -> Option<Part>) {
    variant::push_with_bases(&mut prj.parts, number, find);
}

/// The parts a device uses, resolved (unknown numbers are left out).
pub fn device_parts<'a>(prj: &'a Project, db: Option<&'a PartsDb>, tag: &str) -> Vec<Cow<'a, Part>> {
    prj.devices.get(tag).map(|d| d.parts.iter().filter_map(|r| find_part(prj, db, &r.number)).collect()).unwrap_or_default()
}

/// The part of the device that accessory `number` is attached to: the first of its
/// other parts it fits.
pub fn attached_to<'a>(prj: &'a Project, db: Option<&'a PartsDb>, tag: &str, number: &str) -> Option<Cow<'a, Part>> {
    let acc = find_part(prj, db, number)?;
    device_parts(prj, db, tag).into_iter().find(|main| accessory_fits(prj, db, &acc, main))
}

/// Adds `count` units of accessory `number` to a device; it must fit one of the
/// device's parts. Of an accessory list its accessories are added. Returns the part it is attached to.
pub fn add_accessory(prj: &mut Project, db: &PartsDb, tag: &str, number: &str, count: u32) -> Result<String, String> {
    if !prj.devices.contains_key(tag) {
        return Err(openecraft_i18n::tr_fmt!("Unknown device: {}", tag));
    }
    let Some(part) = find_part(prj, Some(db), number) else { return Err(openecraft_i18n::tr_fmt!("Unknown part: {}", number)) };
    if part.is_accessory_list() {
        let list = part.into_owned();
        return add_list(prj, db, tag, &list, count);
    }
    let main = match attached_to(prj, Some(db), tag, number) {
        Some(m) => m.number.clone(),
        None => return Err(openecraft_i18n::tr_fmt!("{} fits none of the parts of {}", number, tag)),
    };
    if !prj.parts.iter().any(|p| p.number == number) {
        if let Some(p) = stored_part(prj, Some(db), number).cloned() {
            add_part(prj, p);
        }
    }
    add_to_device(prj, db, tag, number, count);
    Ok(main)
}

/// Accessories of devices that fit none of the device's other parts: (device tag,
/// accessory part number).
pub fn loose_accessories(prj: &Project) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (tag, data) in &prj.devices {
        for r in &data.parts {
            let Some(acc) = project_part(prj, &r.number).filter(|p| p.accessory) else { continue };
            if attached_to(prj, None, tag, &acc.number).is_none() {
                out.push((tag.clone(), acc.number.clone()));
            }
        }
    }
    out.sort_by(|a, b| crate::model::natural_cmp(&a.0, &b.0).then(a.1.cmp(&b.1)));
    out
}

// ---------------------------------------------------------------------- devices

/// Functions placed for a device: (kind, connection designations, symbol id).
pub fn placed_functions(prj: &Project, tag: &str) -> Vec<(FnKind, Vec<String>, u64)> {
    all_placed_functions(prj,Some(tag),None).into_iter().map(|(_,k,pins,id,_)|(k,pins,id)).collect()
}

/// A placed function: tag, kind, pins, symbol id and, for a PLC card, the channel.
type PlacedRow<'a> = (&'a str, FnKind, Vec<String>, u64, Option<usize>);

fn all_placed_functions<'a>(prj:&'a Project,tag:Option<&str>,on:Option<&'a [usize]>)->Vec<PlacedRow<'a>> {
    let mut v=Vec::new();
    for pi in prj.device_pages(tag,on) {
        for (_,s) in crate::model::lookup::tagged(prj,pi,tag).into_iter().filter(|(_,s)|!s.is_placement()) {
            if let Some(k) = placed_kind(prj, s) {
                v.push((s.tag.as_str(),k, s.pins.clone(), s.id, None));
            }
        }
    }
    for (pi,si,index) in crate::model::plc_hw::bindings::placed_for(prj,tag,on) {
        let s=&prj.pages[pi].symbols[si];let Some(def)=prj.symbol(&s.sym) else {continue;};let c=&def.plc_channels[index];
        let kind=match (c.input,c.analog) {
            (Some(true),false)=>FnKind::PlcInput,(Some(false),false)=>FnKind::PlcOutput,
            (Some(true),true)=>FnKind::PlcAnalogInput,(Some(false),true)=>FnKind::PlcAnalogOutput,
            (None,_)=>FnKind::Generic,
        };
        let pins=c.pins.iter().filter_map(|i|s.pins.get(*i).cloned().or_else(||def.pins.get(*i).map(|p|p.label.to_owned()))).collect();
        v.push((s.tag.as_str(),kind,pins,s.id,Some(index)));
    }
    v
}

/// The most functions [`available_functions`] lists: a file may hold any count of parts.
const MAX_FUNCTIONS: usize = 100_000;

/// Functions available from the parts of a device (templates × count, at most [`MAX_FUNCTIONS`]); contacts on pins of a
/// plug bring none.
pub fn available_functions(prj: &Project, db: Option<&PartsDb>, tag: &str) -> Vec<FunctionTemplate> {
    let Some(dev) = prj.devices.get(tag) else { return Vec::new() };
    let mut v = Vec::new();
    for r in dev.parts.iter().filter(|r| r.of_device()) {
        // A variant fills the functions of its base (roadmap 2.22); the parts read stay those of
        // the project and the database, so the numbers of kept templates do not shift.
        if let Some(p) = lookup(prj, db, &r.number).map(|p| variant::resolve(p, &|n| stored_part(prj, db, n))) {
            let pieces = if p.functions.is_empty() { 0 } else { r.quantity() };
            v.extend((0..pieces).flat_map(|_| p.functions.iter().cloned()).take(MAX_FUNCTIONS - v.len()));
        }
    }
    v
}

/// Template functions not used by any placed function (shown as reserve contacts): the
/// open templates of [`pair_templates`].
pub fn reserve_functions(prj: &Project, db: Option<&PartsDb>, tag: &str) -> Vec<FunctionTemplate> {
    pair_templates(prj, db, tag).open
}

/// [`reserve_functions`] with the pages that hold the device known: `on`, their indices in order.
pub fn reserve_functions_on(prj: &Project, db: Option<&PartsDb>, tag: &str, on: &[usize]) -> Vec<FunctionTemplate> {
    pairing(prj, db, tag, placed_by_device(prj, Some(tag), Some(on)).remove(tag).unwrap_or_default()).open
}

/// The [`reserve_functions`] of every device by tag: the pages are read once for all devices.
pub fn all_reserve_functions<'a>(prj: &'a Project, db: Option<&PartsDb>) -> Vec<(&'a str, Vec<FunctionTemplate>)> {
    let mut placed = placed_by_device(prj, None, None);
    prj.devices.keys().map(|tag| (tag.as_str(), pairing(prj, db, tag, placed.remove(tag.as_str()).unwrap_or_default()).open)).collect()
}

/// How the function templates of a device's parts fill its functions (device selection).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pairing {
    /// Each paired function with its template.
    pub pairs: Vec<(PlacedFn, FunctionTemplate)>,
    /// Templates no function fills: spare functions the device can still place.
    pub open: Vec<FunctionTemplate>,
    /// Functions no template provides.
    pub unpaired: Vec<PlacedFn>,
}

/// A placed function of [`Pairing`]: its symbol and, for a channel of a PLC card (the
/// channels of a card share its symbol), the channel's index in the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedFn {
    pub id: u64,
    pub channel: Option<usize>,
}

/// A placed function of a device for [`pair_templates`].
struct Placed {
    kind: FnKind,
    pins: Vec<String>,
    id: u64,
    channel: Option<usize>,
    /// Connection points of its symbol, for a template without designations of its own.
    points: usize,
    /// Where it sits: page, then x and y (order of pairing and of designations).
    at: (usize, f32, f32),
    /// The template it keeps ([`SymbolInst::template`](crate::model::SymbolInst::template)); 0 for
    /// the channels of a PLC card, which share the card's symbol.
    template: u32,
}

fn placed_in_order(prj: &Project, tag: &str) -> Vec<Placed> {
    placed_by_device(prj, Some(tag), None).remove(tag).unwrap_or_default()
}

#[cfg(test)]
thread_local! {
    /// How often the placed functions were read from all pages of a project on this thread.
    static WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The page and position of a symbol, its connection points when its kind has functions, and the template it keeps.
type SymbolPlace = (usize, f32, f32, Option<usize>, u32);

/// The placed functions of every device (of `only`, when given) by tag, each list in the order of
/// their places; read from the pages `on`, when given.
fn placed_by_device<'a>(prj: &'a Project, only: Option<&str>, on: Option<&'a [usize]>) -> HashMap<&'a str, Vec<Placed>> {
    #[cfg(test)]
    WALKS.with(|n| n.set(n.get() + 1));
    let mut at: HashMap<(&str, u64), SymbolPlace> = HashMap::new();
    for pi in prj.device_pages(only, on) {
        for (_, s) in crate::model::lookup::tagged(prj, pi, only).into_iter().filter(|(_, s)| !s.is_placement()) {
            // A PLC channel of a card counts its own connection points, not the card's.
            let points = placed_kind(prj, s).and_then(|_| prj.symbol(&s.sym)).map(|d| d.pins.len());
            at.entry((s.tag.as_str(), s.id)).or_insert((pi, s.pos.x, s.pos.y, points, s.template));
        }
    }
    let mut out: HashMap<&str, Vec<Placed>> = HashMap::new();
    for (tag, kind, pins, id, channel) in all_placed_functions(prj, only, on) {
        let (page, x, y, points, template) = at.get(&(tag, id)).copied().unwrap_or((usize::MAX, 0.0, 0.0, None, 0));
        let points = points.unwrap_or(pins.len());
        let template = if channel.is_some() { 0 } else { template };
        out.entry(tag).or_default().push(Placed { kind, pins, id, channel, points, at: (page, x, y), template });
    }
    for v in out.values_mut() {
        v.sort_by(|a, b| a.at.0.cmp(&b.at.0).then(a.at.1.total_cmp(&b.at.1)).then(a.at.2.total_cmp(&b.at.2)));
    }
    out
}

/// Pairs the function templates of a device's parts with its placed functions (further
/// placements of a function are not functions of their own). A function keeps the
/// template it was paired with ([`SymbolInst::template`](crate::model::SymbolInst::template)),
/// then the one whose connection point designations it already has; the others take, in
/// the order of their places, the first template of their kind with as many designations
/// as their symbol has connection points, then any of their kind.
pub fn pair_templates(prj: &Project, db: Option<&PartsDb>, tag: &str) -> Pairing {
    pairing(prj, db, tag, placed_in_order(prj, tag))
}

/// [`pair_templates`] of the device `tag` with its functions `placed`.
fn pairing(prj: &Project, db: Option<&PartsDb>, tag: &str, placed: Vec<Placed>) -> Pairing {
    let (templates, placed, paired) = pair_indexed(prj, db, tag, placed);
    let mut taken = vec![false; templates.len()];
    let mut out = Pairing::default();
    for (f, slot) in placed.iter().zip(paired) {
        let at = PlacedFn { id: f.id, channel: f.channel };
        match slot {
            Some(i) => {
                taken[i] = true;
                out.pairs.push((at, templates[i].clone()));
            }
            None => out.unpaired.push(at),
        }
    }
    out.open = templates.into_iter().zip(taken).filter(|(_, t)| !t).map(|(t, _)| t).collect();
    out
}

/// The templates of the device ([`available_functions`]), its functions `placed` in order and the
/// index of the template each one is paired with.
fn pair_indexed(prj: &Project, db: Option<&PartsDb>, tag: &str, mut placed: Vec<Placed>) -> (Vec<FunctionTemplate>, Vec<Placed>, Vec<Option<usize>>) {
    let templates = available_functions(prj, db, tag);
    // Designations that name another template of its kind go before the template a function
    // keeps: its number shifts when the parts of the device change.
    for f in placed.iter_mut().filter(|f| f.template != 0 && !f.pins.is_empty()) {
        let kept = templates.get(f.template as usize - 1).is_some_and(|t| t.pin_list() == f.pins);
        if !kept && templates.iter().any(|t| t.kind == f.kind && t.pin_list() == f.pins) {
            f.template = 0;
        }
    }
    let mut taken = vec![false; templates.len()];
    let mut paired: Vec<Option<usize>> = vec![None; placed.len()];
    type Fits = fn(&Placed, usize, &FunctionTemplate) -> bool;
    let passes: [Fits; 4] = [
        |f, i, _| f.template as usize == i + 1,
        |f, _, t| !f.pins.is_empty() && t.pin_list() == f.pins,
        |f, _, t| t.pin_list().len() == f.points,
        |_, _, _| true,
    ];
    for fits in passes {
        for (f, slot) in placed.iter().zip(paired.iter_mut()).filter(|(_, slot)| slot.is_none()) {
            if let Some(i) = (0..templates.len()).find(|&i| !taken[i] && templates[i].kind == f.kind && fits(f, i, &templates[i])) {
                taken[i] = true;
                *slot = Some(i);
            }
        }
    }
    (templates, placed, paired)
}

/// The templates no function of device `tag` fills, each with its place in the templates of the
/// device's parts (from 1, as [`SymbolInst::template`](crate::model::SymbolInst::template) keeps
/// it): the functions the device can still place.
pub fn open_templates(prj: &Project, db: Option<&PartsDb>, tag: &str) -> Vec<(u32, FunctionTemplate)> {
    let (templates, _, paired) = pair_indexed(prj, db, tag, placed_in_order(prj, tag));
    templates.into_iter().enumerate().filter(|(i, _)| !paired.contains(&Some(*i))).map(|(i, t)| (i as u32 + 1, t)).collect()
}

/// The functions of device `tag` no template of its parts provides.
pub fn unpaired_functions(prj: &Project, db: Option<&PartsDb>, tag: &str) -> Vec<PlacedFn> {
    pair_templates(prj, db, tag).unpaired
}

/// Lets every function of device `tag` keep the template it is paired with now
/// ([`SymbolInst::template`](crate::model::SymbolInst::template)); a function without one keeps
/// none. Returns how many changed.
pub fn keep_templates(prj: &mut Project, db: Option<&PartsDb>, tag: &str) -> usize {
    let (_, placed, paired) = pair_indexed(prj, db, tag, placed_in_order(prj, tag));
    let kept: BTreeMap<u64, u32> = placed.iter().zip(&paired).filter(|(f, _)| f.channel.is_none()).map(|(f, i)| (f.id, i.map_or(0, |i| i as u32 + 1))).collect();
    let mut changed = 0;
    for s in prj.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| s.tag == tag)).flat_map(|pg| pg.symbols.iter_mut()).filter(|s| s.tag == tag && !s.is_placement()) {
        let template = kept.get(&s.id).copied().unwrap_or(0);
        if s.template != template {
            s.template = template;
            changed += 1;
        }
    }
    changed
}

/// Per function kind: (placed, available) for devices that have parts assigned.
pub fn usage(prj: &Project, db: Option<&PartsDb>, tag: &str) -> BTreeMap<FnKind, (usize, usize)> {
    usage_with(prj, db, tag, &placed_functions(prj, tag))
}

/// The kinds of the placed functions of every device (one pass over the project).
pub fn placed_kinds(prj: &Project) -> std::collections::HashMap<&str, Vec<FnKind>> {
    let mut m: std::collections::HashMap<&str, Vec<FnKind>> = std::collections::HashMap::new();
    for (tag,k,_,_,_) in all_placed_functions(prj,None,None) {
        m.entry(tag).or_default().push(k);
    }
    m
}

/// The kind of function a placed symbol counts as for the templates of the parts: for a device function or a contact that
/// of the definition assigned to it, else that of its symbol ([`crate::model::functions::kind_of`]). The others follow from their
/// symbol: a PLC point can be made another one, a representation in a single line is no function. `None` for a PLC card,
/// whose channels are the functions.
fn placed_kind(prj: &Project, s: &crate::model::SymbolInst) -> Option<FnKind> {
    let def = prj.symbol(&s.sym)?;
    if !def.plc_channels.is_empty() {
        return None;
    }
    let of_device = matches!(def.func, Func::Main { .. } | Func::Auxiliary | Func::Aux(_));
    let kind = if of_device { crate::model::functions::kind_of(prj, s) } else { prj.symbol_kind(&s.sym) };
    kind.or_else(|| {
        if let Some(input) = def.analog_input() {
            return Some(if input { FnKind::PlcAnalogInput } else { FnKind::PlcAnalogOutput });
        }
        let input = def.digital_input()?;
        Some(if input { FnKind::PlcInput } else { FnKind::PlcOutput })
    })
}

/// [`usage`] with the kinds of the placed functions given (see [`placed_kinds`]).
pub fn usage_of(prj: &Project, db: Option<&PartsDb>, tag: &str, placed: &[FnKind]) -> BTreeMap<FnKind, (usize, usize)> {
    let mut m: BTreeMap<FnKind, (usize, usize)> = BTreeMap::new();
    for k in placed {
        m.entry(*k).or_default().0 += 1;
    }
    for f in available_functions(prj, db, tag) {
        m.entry(f.kind).or_default().1 += 1;
    }
    m
}

fn usage_with(prj: &Project, db: Option<&PartsDb>, tag: &str, placed: &[(FnKind, Vec<String>, u64)]) -> BTreeMap<FnKind, (usize, usize)> {
    let mut m: BTreeMap<FnKind, (usize, usize)> = BTreeMap::new();
    for (k, _, _) in placed {
        m.entry(*k).or_default().0 += 1;
    }
    for f in available_functions(prj, db, tag) {
        m.entry(f.kind).or_default().1 += 1;
    }
    m
}

/// Assigns connection designations from the function templates to the placed
/// functions of a device ([`pair_templates`]), and the channel a template names (its
/// description, "Channel A") to the function text of a function without one. Returns how many
/// functions changed.
pub fn apply_designations(prj: &mut Project, db: Option<&PartsDb>, tag: &str) -> usize {
    let pairs = pair_templates(prj, db, tag).pairs;
    let symbols = prj.symbol_table();
    // Those that take designations; the channels of a card have the ones of the card.
    let of_kind: BTreeSet<u64> = prj.pages.iter().flat_map(|pg| &pg.symbols).filter(|s| s.tag == tag && placed_kind(prj, s).is_some()).map(|s| s.id).collect();
    let mut changed = 0;
    for (PlacedFn { id, channel }, t) in pairs {
        let pins = t.pin_list();
        let text = t.description.trim();
        for s in prj.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| s.id == id)).flat_map(|pg| pg.symbols.iter_mut()).filter(|s| s.id == id && s.tag == tag && !s.is_placement()) {
            // PLC channels of a card take their designations from the card.
            let n_pins = symbols.get(&s.sym).map(|d| d.pins.len()).unwrap_or(0);
            let mut done = false;
            if of_kind.contains(&s.id) && n_pins == pins.len() && s.pins != pins {
                s.pins.clone_from(&pins);
                done = true;
            }
            if channel.is_none() && !text.is_empty() && s.function_text.trim().is_empty() {
                s.function_text = text.to_string();
                done = true;
            }
            changed += usize::from(done);
        }
    }
    changed
}

/// What [`select_part`] did: the pairing after it and the functions whose own connection
/// point designations it replaced (symbol id, the designations they had).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    pub pairing: Pairing,
    pub replaced: Vec<(u64, Vec<String>)>,
}

/// Whether the row can be the main part of its device: not an accessory, counted in total or on
/// pins of a plug.
fn is_main_row(prj: &Project, db: Option<&PartsDb>, r: &PartRef) -> bool {
    !r.total && r.of_device() && !find_part(prj, db, &r.number).is_some_and(|p| p.accessory)
}

/// The main part of device `tag`: its first part that is not an accessory, counted in total or on pins.
pub fn main_part<'a>(prj: &'a Project, db: Option<&PartsDb>, tag: &str) -> Option<&'a str> {
    let refs = prj.devices.get(tag)?.parts.as_slice();
    refs.iter().find(|r| is_main_row(prj, db, r)).map(|r| r.number.as_str())
}

/// Device selection: makes `number` the main part of device `tag` (in place of its first
/// part that is not an accessory, else first) and fills its functions from the part's
/// function templates ([`apply_designations`]). The part is copied into the project. With
/// `required`, the part's required accessories it lacks are added to it.
pub fn select_part(prj: &mut Project, db: &PartsDb, tag: &str, number: &str, required: bool) -> Result<Selection, String> {
    let part = find_part(prj, Some(db), number).map(Cow::into_owned).ok_or_else(|| openecraft_i18n::tr_fmt!("Unknown part: {}", number))?;
    if part.accessory {
        return Err(openecraft_i18n::tr_fmt!("{} is an accessory: add it to a part of the device", number));
    }
    refuse_list(&part)?;
    ensure_in_project(prj, db, number);
    // Accessories of the device, wherever their part data is (project, database, catalog).
    let refs = prj.devices.get(tag).map(|d| d.parts.as_slice()).unwrap_or_default();
    let main = refs.iter().position(|r| is_main_row(prj, Some(db), r));
    let again = refs.iter().position(|r| !r.total && r.of_device() && r.number == number);
    let dev = prj.devices.entry(tag.to_string()).or_default();
    // The replaced part keeps its place and quantity; a part assigned already is not
    // assigned twice.
    match main {
        Some(i) => {
            // The row keeps its id and becomes the main part (roadmap 2.22).
            for r in dev.parts.iter_mut().filter(|r| r.role == openecraft_parts::PartRole::Main) {
                r.role = openecraft_parts::PartRole::Further;
            }
            dev.parts[i].number = number.into();
            dev.parts[i].role = openecraft_parts::PartRole::Main;
            if let Some(j) = again.filter(|&j| j != i) {
                dev.parts.remove(j);
            }
        }
        None => dev.parts.insert(0, PartRef { number: number.into(), count: 1, total: false, ..Default::default() }),
    }
    if required {
        prj.settle_part_refs();
        let main = prj.devices[tag].parts.iter().find(|r| r.role == openecraft_parts::PartRole::Main).map(|r| r.id);
        add_required_accessories(prj, db, tag, main);
    }
    let own = |prj: &Project| -> BTreeMap<u64, Vec<String>> {
        prj.pages.iter().flat_map(|pg| &pg.symbols).filter(|s| s.tag == tag && !s.is_placement() && s.pins.iter().any(|p| !p.is_empty())).map(|s| (s.id, s.pins.clone())).collect()
    };
    let before = own(&*prj);
    // The templates kept belong to the part before: the functions pair anew.
    for s in prj.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| s.tag == tag)).flat_map(|pg| pg.symbols.iter_mut()).filter(|s| s.tag == tag) {
        s.template = 0;
    }
    apply_designations(prj, Some(db), tag);
    keep_templates(prj, Some(db), tag);
    let after = own(&*prj);
    let replaced = before.into_iter().filter(|(id, pins)| after.get(id) != Some(pins)).collect();
    prj.settle_part_refs();
    Ok(Selection { pairing: pair_templates(prj, Some(db), tag), replaced })
}

/// Device selection: does the part fit a device with these placed functions?
/// The part must provide the main function (or, without one, any placed function).
pub fn fits_device(part: &Part, placed: &[(FnKind, Vec<String>, u64)], main: Option<FnKind>) -> bool {
    if part.functions.is_empty() {
        return false;
    }
    match main {
        Some(m) => part.functions.iter().any(|f| f.kind == m),
        None => placed.iter().any(|(k, _, _)| part.functions.iter().any(|f| f.kind == *k)),
    }
}

/// Main function kind of a device, if one is placed.
pub fn main_kind(prj: &Project, tag: &str) -> Option<FnKind> {
    prj.pages
        .iter()
        .flat_map(|pg| pg.symbols.iter())
        .filter(|s| s.tag == tag)
        .find(|s| prj.symbol(&s.sym).map(|d| matches!(s.func(&d), Func::Main { .. })).unwrap_or(false))
        .and_then(|s| placed_kind(prj, s))
}

/// The components of an assembly for `qty` assemblies, nested assemblies resolved
/// (quantities multiplied), in the order of first use.
pub fn assembly_components(prj: &Project, number: &str, qty: f32) -> Vec<(String, f32)> {
    let mut out: Vec<(String, f32)> = Vec::new();
    for (_, sub, n) in assembly_rows(prj, number, qty) {
        match out.iter_mut().find(|x| x.0 == sub) {
            Some(x) => x.1 += n,
            None => out.push((sub, n)),
        }
    }
    out
}

/// The components of an assembly for `qty` assemblies at any depth, each with the assemblies it
/// is in from `number` down and its quantity (multiplied down the way), in the order met. A
/// component that names a part of its own way again ends there ([`assembly_cycle`]).
pub fn assembly_rows(prj: &Project, number: &str, qty: f32) -> Vec<(Vec<String>, String, f32)> {
    fn walk(prj: &Project, number: &str, qty: f32, path: &mut Vec<String>, out: &mut Vec<(Vec<String>, String, f32)>) {
        let Some(part) = find_part(prj, None, number) else { return };
        path.push(number.to_string());
        for c in &part.components {
            if path.contains(&c.number) {
                continue;
            }
            let n = qty * c.quantity;
            out.push((path.clone(), c.number.clone(), n));
            walk(prj, &c.number, n, path, out);
        }
        path.pop();
    }
    let mut out = Vec::new();
    walk(prj, number, qty, &mut Vec::new(), &mut out);
    out
}

/// The way an assembly contains itself: the part numbers from `number` down to the one whose
/// components name it again, none when it does not. `components` gives the component numbers of
/// a part.
pub fn assembly_cycle(number: &str, components: &dyn Fn(&str) -> Vec<String>) -> Option<Vec<String>> {
    fn walk(number: &str, at: &str, components: &dyn Fn(&str) -> Vec<String>, path: &mut Vec<String>, seen: &mut BTreeSet<String>) -> bool {
        path.push(at.to_string());
        for c in components(at) {
            if c == number || (seen.insert(c.clone()) && walk(number, &c, components, path, seen)) {
                return true;
            }
        }
        path.pop();
        false
    }
    let mut path = Vec::new();
    walk(number, number, components, &mut path, &mut BTreeSet::new()).then_some(path)
}

#[cfg(test)]
mod tests;
