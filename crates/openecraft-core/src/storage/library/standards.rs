//! The items of the standards other than General as library files (roadmap 3.6 PR 3):
//! `library/<standard>/<kind>/<stem>.json` in the envelope of General's files, the order of a kind in
//! `library/<standard>/<kind>.order.json`.
//!
//! The project keeps them in `Project::standards` (`libraries`, their IDs in `ids`), which the split
//! format holds in the index. [`extract`] takes them out of it and [`restore`] puts them back. A key is that of
//! `Standards::libraries`: a report scheme has the full one (`parts_list/Compact`), where General's file keeps the
//! name. Only the kinds a standard can hold (`Standards::holds_kind`) have files.
//!
//! The manifest of the folder names the standards whose folders are the project's ([`Named`]). A folder it does not
//! name was put there by somebody else: it is not read, its files stay, and the items the project has in that
//! standard stay in the index until its files were taken (`apply_library_files`) or are gone.

use super::*;
use crate::model::standards::{Library, Standards, GENERAL};
use serde::de::IgnoredAny;

/// The field of the index that holds the standards.
const FIELD: &str = "standards";

/// The standards whose library folders are the project's: General and those the manifest names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Named(BTreeSet<String>);

/// The first folder layout whose manifest names the standards whose library folders are the project's.
pub const STANDARDS_LAYOUT: u32 = 29;

impl Named {
    /// Of the `standards` a manifest of the folder layout `layout` names. A folder of an older layout has General's alone:
    /// what else is in `library/` was put there by somebody else.
    pub fn by(layout: u32, standards: &[String]) -> Named {
        if layout < STANDARDS_LAYOUT { Named::default() } else { Named::of(standards) }
    }

    /// [`Named::by`] of the content of a manifest; one that cannot be read names none.
    pub fn of_manifest(content: &[u8]) -> Named {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Manifest {
            layout: u32,
            standards: Vec<String>,
        }
        let Manifest { layout, standards } = serde_json::from_slice(content).unwrap_or_default();
        Named::by(layout, &standards)
    }

    /// Of the names `standards`, those a folder can have.
    pub fn of<S: AsRef<str>>(standards: impl IntoIterator<Item = S>) -> Named {
        Named(standards.into_iter().map(|s| s.as_ref().to_string()).filter(|s| has_folder(s)).collect())
    }

    /// These and those of `standards` a folder can have.
    pub fn with<S: AsRef<str>>(mut self, standards: impl IntoIterator<Item = S>) -> Named {
        self.0.extend(Named::of(standards).0);
        self
    }

    /// Whether the folder of `standard` is the project's.
    pub fn has(&self, standard: &str) -> bool {
        standard == GENERAL || self.0.contains(standard)
    }

    /// Whether `rel` is a library file of the project.
    pub fn is_file(&self, rel: &str) -> bool {
        standard_of(rel).is_some_and(|standard| self.has(standard))
    }
}

/// Whether a standard named so has a folder of its own: one other than General whose name is as folders hold it.
fn has_folder(standard: &str) -> bool {
    standard != GENERAL && Standards::name(standard).is_some_and(|name| name == standard)
}

/// The standard, the kind and the file name (none: the order of the kind) of a library file of a standard other than
/// General.
fn parts(rel: &str) -> Option<(&str, &'static Kind, Option<&str>)> {
    let rest = rel.strip_prefix(DIR)?.strip_prefix('/')?;
    let (standard, rest) = rest.split_once('/').filter(|(standard, _)| has_folder(standard))?;
    let kind = |name: &str| KINDS.iter().find(|k| k.name == name && Standards::holds_kind(name));
    match rest.split_once('/') {
        Some((name, file)) if !file.contains('/') && file.ends_with(".json") && file != ".json" => Some((standard, kind(name)?, Some(file))),
        Some(_) => None,
        None => Some((standard, kind(rest.strip_suffix(".order.json")?)?, None)),
    }
}

/// The standard of the library file `rel`, General or another; none for any other file. Whether the folder of
/// another is the project's, [`Named`] tells.
pub fn standard_of(rel: &str) -> Option<&str> {
    if is_file(rel) {
        return Some(STANDARD);
    }
    parts(rel).map(|(standard, ..)| standard)
}

/// The name of the kind of the library file `rel` of any standard.
pub(crate) fn kind_of(rel: &str) -> Option<&str> {
    let standard = standard_of(rel)?;
    let rest = &rel[DIR.len() + standard.len() + 2..];
    Some(rest.split_once('/').map_or_else(|| rest.strip_suffix(".order.json").unwrap_or(rest), |(kind, _)| kind))
}

/// `kind` of `standard` as [`with_files`] and the messages name it: `title_block`, `acme/title_block`.
pub fn kind_in(standard: &str, kind: &str) -> String {
    if standard == GENERAL {
        kind.to_string()
    } else {
        format!("{standard}/{kind}")
    }
}

/// The key of an item of `kind` that holds it, as `standards::Item::key` gives it; none: no key.
fn key_of(kind: &Kind, head: &Head) -> Option<String> {
    let field = match kind.source {
        Source::List { key, .. } | Source::Whole { key, .. } => key,
        Source::Map { .. } | Source::One { .. } => return None,
    };
    let key = head.text(field).filter(|key| !key.is_empty())?;
    Some(if kind.name == "report_scheme" { format!("{}/{key}", head.text("kind").unwrap_or_default()) } else { key })
}

/// An item of a kind as the index holds it.
struct Entry {
    /// Empty: it has none.
    key: String,
    name: Option<String>,
    item: Box<RawValue>,
}

/// The items `held` of `kind`, in their order.
fn entries(kind: &Kind, held: &Node) -> Result<Vec<Entry>, String> {
    Ok(match (&kind.source, held) {
        (Source::Map { .. }, Node::Map(map)) => map.iter().map(|(key, item)| Ok(Entry { key: key.clone(), name: None, item: to_raw(item)? })).collect::<Result<_, String>>()?,
        (Source::List { .. } | Source::Whole { .. }, Node::List(list)) => list
            .iter()
            .map(|item| {
                let item = to_raw(item)?;
                let head = Head::of(&item);
                Ok(Entry { key: key_of(kind, &head).unwrap_or_default(), name: head.text("name"), item })
            })
            .collect::<Result<_, String>>()?,
        (Source::One { key, .. }, item) => {
            let item = to_raw(item)?;
            if empty(&item) { Vec::new() } else { vec![Entry { key: key.to_string(), name: None, item }] }
        }
        _ => Vec::new(),
    })
}

/// The keys of the items `held` of the kind `kind` of a standard, as the index holds them.
pub(crate) fn keys_held(kind: &str, held: &Node) -> Vec<String> {
    let Some(kind) = KINDS.iter().find(|k| k.name == kind) else { return Vec::new() };
    entries(kind, held).unwrap_or_default().into_iter().map(|item| item.key).filter(|key| !key.is_empty()).collect()
}

/// The entries `name` of the object `node`; none when it holds no object of that name.
fn object<'a>(node: &'a mut [(String, Node)], name: &str) -> Option<&'a mut Vec<(String, Node)>> {
    node.iter_mut().find(|(key, _)| key == name).and_then(|(_, node)| match node {
        Node::Map(map) => Some(map),
        _ => None,
    })
}

/// [`object`], made when there is none.
fn object_made<'a>(node: &'a mut Vec<(String, Node)>, name: &str) -> &'a mut Vec<(String, Node)> {
    if object(node, name).is_none() {
        node.retain(|(key, _)| key != name);
        node.push((name.to_string(), Node::Map(Vec::new())));
    }
    object(node, name).expect("just made")
}

/// The standards the index holds, as its JSON object.
fn standards_in(records: &mut Records, files: &Files) -> Result<Vec<(String, Node)>, String> {
    Ok(match records.get(files, INDEX)?.0.get(FIELD).map(|raw| node_of(raw)).transpose()? {
        Some(Node::Map(map)) => map,
        _ => Vec::new(),
    })
}

/// Puts the standards `node` into the index (empty: none).
fn put_standards(records: &mut Records, files: &Files, node: Vec<(String, Node)>) -> Result<(), String> {
    let (fields, changed) = records.get(files, INDEX)?;
    if node.is_empty() {
        fields.remove(FIELD);
    } else {
        fields.insert(FIELD.into(), to_raw(&Node::Map(node))?);
    }
    *changed = true;
    Ok(())
}

/// The IDs of the items by standard, as the index holds them.
fn ids_in(node: &[(String, Node)]) -> Result<BTreeMap<String, Ids>, String> {
    let Some((_, ids)) = node.iter().find(|(key, _)| key == "ids") else { return Ok(BTreeMap::new()) };
    serde_json::from_str(to_raw(ids)?.get()).map_err(|e| e.to_string())
}

fn put_ids(node: &mut Vec<(String, Node)>, ids: &BTreeMap<String, Ids>) -> Result<(), String> {
    node.retain(|(key, _)| key != "ids");
    if !ids.is_empty() {
        node.push(("ids".into(), node_of(&to_raw(ids)?)?));
    }
    Ok(())
}

/// Takes the items of the standards out of the index into their library files, but for the standards `held`; their
/// keys go into `filed` (`<standard>/<kind>`), by which the merge driver knows them. The items of a kind of which one
/// has no key, or shares it or its file name with another, stay in the index with their IDs.
pub(super) fn extract(files: &mut Files, records: &mut Records, held: &BTreeSet<String>, filed: &mut Filed) -> Result<(), String> {
    let mut node = standards_in(records, files)?;
    let mut ids = ids_in(&node)?;
    let Some(libraries) = object(&mut node, "libraries") else { return Ok(()) };
    let mut moved = false;
    for (standard, library) in libraries.iter_mut().filter(|(name, _)| has_folder(name) && !held.contains(name)) {
        let Node::Map(library) = library else { continue };
        let own = ids.entry(standard.clone()).or_default();
        for kind in KINDS.iter().filter(|k| Standards::holds_kind(k.name)) {
            let Some((_, items)) = library.iter().find(|(name, _)| name == kind.name) else { continue };
            let items = entries(kind, items)?;
            let stems: Vec<String> = items.iter().map(|item| stem_of(&item.key)).collect();
            if items.is_empty() || items.iter().any(|item| item.key.is_empty()) || stems.iter().collect::<BTreeSet<_>>().len() != items.len() {
                continue;
            }
            let keys = filed.entry(kind_in(standard, kind.name)).or_default();
            for (Entry { key, name, item }, stem) in items.into_iter().zip(&stems) {
                files.insert(format!("{}{stem}.json", item_dir_of(standard, kind)), wrap_of(standard, kind, &key, name, item, own)?);
                keys.insert(key);
            }
            if matches!(kind.source, Source::List { .. } | Source::Whole { .. }) {
                files.insert(order_path_of(standard, kind), order_file(&stems)?);
            }
            library.retain(|(name, _)| name != kind.name);
            own.remove(kind.name);
            moved = true;
        }
    }
    if !moved {
        return Ok(());
    }
    libraries.retain(|(_, library)| !matches!(library, Node::Map(map) if map.is_empty()));
    if libraries.is_empty() {
        node.retain(|(key, _)| key != "libraries");
    }
    ids.retain(|_, ids| !ids.is_empty());
    put_ids(&mut node, &ids)?;
    put_standards(records, files, node)
}

/// Puts the items of the library files of the standards other than General among `library` into the index. A key the
/// index holds too (a save that stopped, a merge with a branch of an older layout, which the merge driver reports)
/// is that of its file; an item only the index holds stays, after those of the files.
pub(super) fn restore(files: &Files, library: &Files, records: &mut Records) -> Result<(), String> {
    let mut found: BTreeMap<(&str, &str), Vec<(&str, Envelope)>> = BTreeMap::new();
    let mut orders: BTreeMap<(&str, &str), Vec<String>> = BTreeMap::new();
    for (path, content) in library {
        let Some((standard, kind, file)) = parts(path) else { continue };
        let invalid = |why: String| tr_fmt!("Not a valid project file: {}", format!("{path}: {why}"));
        let at = (standard, kind.name);
        let Some(file) = file else {
            orders.insert(at, serde_json::from_slice(content).map_err(|e| invalid(e.to_string()))?);
            continue;
        };
        let envelope: Envelope = serde_json::from_slice(content).map_err(|e| invalid(e.to_string()))?;
        if envelope.format > VERSION {
            return Err(invalid(format!("format {}", envelope.format)));
        }
        found.entry(at).or_default().push((file.strip_suffix(".json").unwrap_or(file), envelope));
    }
    if found.is_empty() {
        return Ok(());
    }
    let mut node = standards_in(records, files)?;
    let mut ids = ids_in(&node)?;
    let mut taken: BTreeSet<String> = ids.values().flat_map(|ids| ids.values()).flat_map(|ids| ids.values().cloned()).collect();
    // The IDs the envelopes name: standard, kind, key, ID and whether the file is that of the key.
    let mut claims: Vec<(&str, &str, String, String, bool)> = Vec::new();
    for ((standard, name), mut items) in found {
        let Some(kind) = KINDS.iter().find(|k| k.name == name) else { continue };
        let of_kind = object_made(object_made(&mut node, "libraries"), standard);
        let held = of_kind.iter().find(|(key, _)| key == name).map(|(_, held)| entries(kind, held)).transpose()?.unwrap_or_default();
        let key = |envelope: &Envelope| match kind.source {
            Source::One { key, .. } => key.to_string(),
            _ => key_of(kind, &Head::of(&envelope.item)).unwrap_or_else(|| envelope.key.clone()),
        };
        for (stem, envelope) in &items {
            let key = key(envelope);
            // A file copied from the folder of another standard brings that one's ID: not this item's.
            let derived = |key: &str| envelope.id == Project::derived_standard_library_id(standard, name, key);
            let own = !matches!(kind.source, Source::One { .. }) && envelope.standard == standard && !envelope.id.is_empty() && !key.is_empty();
            if own && !derived(&key) && !derived(&envelope.key) {
                let of_key = *stem == stem_of(&key);
                claims.push((standard, name, key, envelope.id.clone(), of_key));
            }
        }
        let content = match kind.source {
            Source::List { .. } | Source::Whole { .. } => {
                let order = orders.remove(&(standard, name)).unwrap_or_default();
                let rank: HashMap<&str, usize> = order.iter().enumerate().map(|(at, stem)| (stem.as_str(), at)).collect();
                items.sort_by_key(|(stem, _)| rank.get(stem).copied().unwrap_or(usize::MAX));
                let keys: BTreeSet<String> = items.iter().map(|(_, envelope)| key(envelope)).collect();
                let left = held.iter().filter(|item| item.key.is_empty() || !keys.contains(&item.key)).map(|item| &item.item);
                Node::List(items.iter().map(|(_, envelope)| &envelope.item).chain(left).map(|item| node_of(item)).collect::<Result<_, _>>()?)
            }
            Source::Map { .. } => {
                // The file of its key last: it wins over a copy that names the same key.
                items.sort_by_key(|(stem, envelope)| *stem == stem_of(&envelope.key));
                let mut map: BTreeMap<String, Node> = held.iter().map(|item| Ok((item.key.clone(), node_of(&item.item)?))).collect::<Result<_, String>>()?;
                for (_, envelope) in &items {
                    map.insert(envelope.key.clone(), node_of(&envelope.item)?);
                }
                Node::Map(map.into_iter().collect())
            }
            Source::One { key, .. } => {
                let Some((_, envelope)) = items.iter().find(|(stem, _)| *stem == stem_of(key)).or(items.first()) else { continue };
                node_of(&envelope.item)?
            }
        };
        of_kind.retain(|(key, _)| key != name);
        of_kind.push((name.to_string(), content));
    }
    // An ID two files name (a copy, a merge) stays with the file of its key, else with the first.
    claims.sort_by_key(|claim| !claim.4);
    for (standard, kind, key, id, _) in claims {
        if taken.insert(id.clone()) {
            ids.entry(standard.to_string()).or_default().entry(kind.to_string()).or_default().insert(key, id);
        }
    }
    put_ids(&mut node, &ids)?;
    put_standards(records, files, node)
}

/// The items of the standards other than General among `files`: of their library files, then those the index holds.
pub(super) fn items(files: &Files, records: &mut Records, out: &mut Items) -> Result<(), String> {
    for (path, content) in files {
        let Some((standard, kind, Some(_))) = parts(path) else { continue };
        let envelope: Envelope<Value> = serde_json::from_slice(content).map_err(|e| tr_fmt!("Not a valid project file: {}", format!("{path}: {e}")))?;
        let hash = item_hash(&envelope.item);
        out.items.push(Item { standard: standard.into(), kind: kind.name.into(), key: envelope.key, id: envelope.id, hash });
    }
    let mut node = standards_in(records, files)?;
    let ids = ids_in(&node)?;
    for (standard, library) in object(&mut node, "libraries").into_iter().flatten().filter(|(name, _)| name != GENERAL) {
        let Node::Map(library) = library else { continue };
        for (name, held) in library.iter() {
            let Some(kind) = KINDS.iter().find(|k| k.name == name && Standards::holds_kind(name)) else { continue };
            let held: Vec<(String, Value)> = entries(kind, held)?.into_iter().map(|e| Ok((e.key, serde_json::from_str(e.item.get()).map_err(|e| e.to_string())?))).collect::<Result<_, String>>()?;
            let of_kind = ids.get(standard.as_str()).and_then(|ids| ids.get(name));
            list_held(standard, kind, &held, &|key| of_kind.and_then(|ids| ids.get(key)).cloned(), out);
        }
    }
    Ok(())
}

/// The files of `known` (paths below `library/`) of standards other than General that `files`, written with the
/// index, no longer hold.
pub(super) fn stale<'a>(files: &'a Files, known: Vec<String>) -> impl Iterator<Item = String> + 'a {
    known.into_iter().filter(|rel| parts(rel).is_some() && !files.contains_key(rel))
}

/// The standards other than General the index `content` names (`Standards::named`) that can have a folder.
pub(crate) fn named_in(content: &[u8]) -> Result<Vec<String>, String> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Named {
        order: Vec<String>,
        kinds: BTreeMap<String, Vec<String>>,
        libraries: BTreeMap<String, IgnoredAny>,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct InProject {
        standards: Named,
    }
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct InIndex {
        project: InProject,
    }
    let Named { order, kinds, libraries } = serde_json::from_slice::<InIndex>(content).map_err(|e| e.to_string())?.project.standards;
    let standards = Standards { order, kinds, libraries: libraries.into_keys().map(|name| (name, Library::default())).collect(), ..Default::default() };
    Ok(standards.named().into_iter().filter(|name| has_folder(name)).map(String::from).collect())
}

/// Gives `prj` items in two standards, `acme` and `iec`, each with an ID of its own.
#[cfg(test)]
pub(crate) fn with_standards(mut prj: Project) -> Project {
    let before = prj.clone();
    let library = |json: Value| serde_json::from_value::<Library>(json).unwrap();
    let acme = library(serde_json::json!({
        "title_block": [{ "name": "Client" }, { "name": "Cover" }],
        "report_form": { "parts_list": { "title": "Parts of the client" } },
        "report_scheme": [{ "name": "Compact", "kind": "parts_list" }, { "name": "Compact", "kind": "device_list" }],
        "plot_style_table": { "color_dependent": true, "styles": [] },
    }));
    prj.standards.libraries.insert("acme".into(), acme);
    prj.standards.libraries.insert("iec".into(), library(serde_json::json!({ "plot_frame": [{ "name": "A3 client" }], "title_block": [{ "name": "Client" }] })));
    prj.standards.order = vec!["acme".into(), "iec".into()];
    prj.sync_device_ids();
    prj.sync_library_ids(&before);
    prj
}

#[cfg(test)]
mod tests;
