//! Configurator commands: options, rules and what the rules generated; configurations of macros with components.

use crate::params::{optional, optional_values, param, param_values, Args, Kind};
use crate::{Ctx, Info, Plugin, Registry};
use super::drawing::{given_values, input_text};
use super::{add_ctx_commands, common, info, CtxSpec};
use openecraft_core::config::instances::{self as pages, convert, Detached, Lost, Made, Object, Pages, Replaced, Run};
use openecraft_core::config::{self, ConfigOption, Rule};
use openecraft_core::macro_boxes::{live_items, MacroBox};
use openecraft_core::macro_class::components::{component_tree, Node, State};
use openecraft_core::macro_class::instances;
use openecraft_core::macro_class::MacroClassExt;
use openecraft_core::macros::{self, MacroLibrary};
use openecraft_core::model::config::{ConfigInstance, Pin};
use openecraft_core::model::macro_class::Values;
use openecraft_core::model::{Page, Project};
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub struct Configurator;

impl Plugin for Configurator {
    fn info(&self) -> Info {
        info("configurator", tr_const!("Configurator"), tr_const!("Options and rules of the configurator"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)
    }
}

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_macro_boxes",
        help: tr_const!("Lists the macros placed on the pages (macro boxes) with macro, variant, placeholder values and number of items"),
        params: &[],
        run: |c, a| list_macro_boxes(c.project(), a),
    },
    CtxSpec {
        name: "get_configuration",
        help: tr_const!("Shows the options and rules of the configurator"),
        params: &[],
        run: |c, a| get_configuration(c.project(), a),
    },
    CtxSpec {
        name: "made_by",
        help: tr_const!("Names the configurator rule, or the configuration and the path of its component, that generated a page, an item or the symbols of a device, or lists what a rule generated (give one of page, id, device and rule)"),
        params: &[
            optional("page", Kind::Str, tr_const!("Page name as shown by list_pages")),
            optional("id", Kind::Int, tr_const!("Item id")),
            optional("device", Kind::Str, tr_const!("Device tag")),
            optional("rule", Kind::Str, tr_const!("Key of a rule (get_configuration)")),
        ],
        run: |c, a| made_by(c.project(), a),
    },
    CtxSpec {
        name: "show_component_tree",
        help: tr_const!("Shows the macros a macro contains with the given values (define_macro, components): each with its path, macro, values, structure identifiers, whether it is a page, its state (on, off or error), the error and its pin; the project stays as it is"),
        params: &[
            optional("macro", Kind::Str, tr_const!("Native macro JSON, or a macro library (JSON) with the macro given by name")),
            optional("name", Kind::Str, tr_const!("Macro of the library (default: its only macro)")),
            optional("values", Kind::Object, tr_const!("Values of the macro's parameters and placeholders by name")),
            optional("instance", Kind::Str, tr_const!("Name or id of a configuration, in place of macro, name and values")),
        ],
        run: |c, a| show_component_tree(c.project(), a),
    },
    CtxSpec {
        name: "set_option",
        help: tr_const!("Creates or changes a configurator option"),
        params: &[
            param("name", Kind::Str, tr_const!("Option name, e.g. STARTER")),
            optional("choices", Kind::Str, tr_const!("Allowed values separated by commas (empty: any value)")),
            optional("value", Kind::Str, tr_const!("Chosen value")),
        ],
        run: set_option,
    },
    CtxSpec {
        name: "delete_option",
        help: tr_const!("Deletes a configurator option"),
        params: &[param("name", Kind::Str, tr_const!("Option name"))],
        run: delete_option,
    },
    CtxSpec {
        name: "add_rule",
        help: tr_const!("Adds a configurator rule: insert a macro when the condition holds"),
        params: &[
            param("macro", Kind::Str, tr_const!("Macro name")),
            optional("variant", Kind::Str, tr_const!("Variant (empty: the first)")),
            optional("values", Kind::Str, tr_const!("Placeholder values KEY=value; KEY2=value (may use {OPTION})")),
            optional("condition", Kind::Str, tr_const!("OPTION=value, OPTION!=value, OPTION=a|b joined by & (empty: always)")),
        ],
        run: add_rule,
    },
    CtxSpec {
        name: "delete_rule",
        help: tr_const!("Deletes a configurator rule"),
        params: &[param("number", Kind::Int, tr_const!("Rule number, from 1"))],
        run: delete_rule,
    },
    CtxSpec {
        name: "convert_configurator",
        help: tr_const!("Makes a macro with components and a configuration of the configurator: options become parameters, rules components, and their generated pages stay as they are and belong to the configuration. Refused with the reasons when a macro is missing or a rule would give something else. Lists the options with a new name (renamed), those that stay for the conditions of project options (kept_options), the pages and those the next run changes or deletes (outdated)"),
        params: &[
            optional("library", Kind::Str, tr_const!("Macro library (JSON) with the macros of the rules (default: the macros the project keeps)")),
            optional("name", Kind::Str, tr_const!("Name of the macro and the configuration (default: Configurator)")),
        ],
        run: |c, a| c.edit(|p| convert_configurator(p, a)),
    },
    CtxSpec {
        name: "list_config_instances",
        help: tr_const!("Lists the configurations of the project, macros with components and their values: id, name, macro, values, structure identifiers, section, pins, the number of components that are on, and the errors"),
        params: &[],
        run: |c, _| Ok(Value::Array(c.project().configuration.instances.iter().map(|i| instance_json(c.project(), i)).collect())),
    },
    CtxSpec {
        name: "create_config_instance",
        help: tr_const!("Creates a configuration from a macro with components and values; the project keeps every macro it can contain. generate_configuration makes its pages"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the configuration")),
            param("macro", Kind::Str, tr_const!("Name of the macro")),
            optional("library", Kind::Str, tr_const!("Macro library (JSON) with the macro and those it contains (default: the macros the project keeps)")),
            optional("values", Kind::Object, tr_const!("Values of the macro's parameters and placeholders by name")),
            optional("structure", Kind::Object, STRUCTURE),
            optional("section", Kind::Str, SECTION),
        ],
        run: |c, a| c.edit(|p| create_config_instance(p, a)),
    },
    CtxSpec {
        name: "set_config_values",
        help: tr_const!("Changes values, structure identifiers and the section of a configuration; those not named stay"),
        params: &[
            param("instance", Kind::Str, INSTANCE),
            optional("values", Kind::Object, tr_const!("Values by name; null takes one back")),
            optional("structure", Kind::Object, STRUCTURE),
            optional("section", Kind::Str, SECTION),
        ],
        run: |c, a| {
            c.edit(|p| {
                let id = instance_id(p, a)?;
                set_given(p, id, a)
            })
        },
    },
    CtxSpec {
        name: "pin_component",
        help: tr_const!("Decides for one component of a configuration whether it is there, whatever its rule says"),
        params: &[
            param("instance", Kind::Str, INSTANCE),
            param("path", Kind::Str, tr_const!("Path of the component (show_component_tree), e.g. pump[2]; empty: the macro itself")).no_file(),
            param_values("pin", tr_const!("on, off (with everything below it), detached (its page is yours and is not generated) or none (its rule decides again)"), &["on", "off", "detached", "none"]),
        ],
        run: |c, a| c.edit(|p| pin_component(p, a)),
    },
    CtxSpec {
        name: "generate_configuration",
        help: tr_const!("Makes the pages of a configuration follow it, one for each component whose macro is a page: inserts what is missing, changes in place what no longer fits and deletes the pages whose component is gone, with the devices only they had. What was changed by hand, is released or switched off stays and is listed in conflicts with the reason: a symbol, a text or the description of a page that follows, or a whole page; replace gives what it names the generated state. Lists inserted, changed and deleted pages, what was replaced, kept_devices (changed by hand) and the components that fail"),
        params: &[
            param("instance", Kind::Str, INSTANCE),
            optional("replace", Kind::List, tr_const!("What was changed by hand and is to be as generated: ids of pages, symbols and texts, or entries of conflicts as they are listed ({\"id\": page, \"child\": key}; without child the page as a whole, with all that was changed on it)")),
            optional("dry_run", Kind::Bool, tr_const!("Only list what a run would do, change nothing")),
        ],
        run: |c, a| if a.flag("dry_run") { plan_configuration(c.project(), a) } else { c.edit(|p| generate_configuration(p, a)) },
    },
    CtxSpec {
        name: "detach_generated",
        help: tr_const!("Takes pages, or symbols, texts and descriptions on them, out of what a configuration generates: they are yours from then on, and no run lists, changes or draws them again. The component of a page is pinned as detached"),
        params: &[param("objects", Kind::List, tr_const!("Ids of pages, symbols and texts, or entries of conflicts as generate_configuration lists them ({\"id\": page, \"child\": key}; an empty child: the description; without child the page as a whole)"))],
        run: |c, a| c.edit(|p| detach_generated(p, a)),
    },
    CtxSpec {
        name: "delete_config_instance",
        help: tr_const!("Deletes a configuration; the project goes on keeping its macros"),
        params: &[
            param("instance", Kind::Str, INSTANCE),
            optional_values("pages", tr_const!("What becomes of its generated pages, needed when there are some: keep (they are yours from then on) or delete"), &["keep", "delete"]),
        ],
        run: |c, a| {
            c.edit(|p| {
                let id = instance_id(p, a)?;
                let choice = a.str("pages").map(|v| if v == "keep" { Pages::Keep } else { Pages::Delete });
                let names = pages::delete(p, id, choice)?;
                Ok(json!({ "deleted": id, "pages": names }))
            })
        },
    },
];

const INSTANCE: &str = tr_const!("Name or id of the configuration");
const STRUCTURE: &str = tr_const!("Structure identifiers by aspect (assignment, function, installation, location, other, product); null takes one back");
const SECTION: &str = tr_const!("Number of the section its pages come into (empty: none)");

fn configuration(prj: &Project) -> Result<Value, String> {
    let cfg = &prj.configuration;
    Ok(json!({
        "options": cfg.options.iter().map(|o| json!({ "name": o.name, "choices": o.choices, "value": o.value })).collect::<Vec<_>>(),
        "rules": cfg.rules.iter().enumerate().map(|(i, r)| json!({ "number": i + 1, "key": r.key, "macro": r.macro_name, "variant": r.variant, "values": r.values, "condition": r.condition })).collect::<Vec<_>>(),
    }))
}

fn get_configuration(prj: &Project, _: &Args) -> Result<Value, String> {
    configuration(prj)
}

fn set_option(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let cfg = &mut prj.configuration;
        let name = a.req("name").trim().to_string();
        if name.is_empty() {
            return Err(tr_fmt!("Missing parameter: {}", "name"));
        }
        let mut o = cfg.options.iter().find(|o| o.name == name).cloned().unwrap_or(ConfigOption { name, ..Default::default() });
        if let Some(c) = a.str("choices") {
            o.choices = c.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        }
        if let Some(v) = a.str("value") {
            o.value = v.trim().into();
        }
        if !o.choices.is_empty() && !o.choices.contains(&o.value) {
            return Err(tr_fmt!("Option {}: {} is not one of its choices", o.name, o.value));
        }
        match cfg.options.iter_mut().find(|x| x.name == o.name) {
            Some(x) => *x = o,
            None => cfg.options.push(o),
        }
        configuration(prj)
    })
}

fn delete_option(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let cfg = &mut prj.configuration;
        let i = cfg.options.iter().position(|o| o.name == a.req("name")).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("Unknown option {}", a.req("name"))))?;
        cfg.options.remove(i);
        configuration(prj)
    })
}

fn add_rule(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let condition = a.str("condition").unwrap_or("");
        prj.configuration.holds(condition)?;
        if a.req("macro").trim().is_empty() {
            return Err(tr_fmt!("Missing parameter: {}", "macro"));
        }
        let rule = Rule {
            key: prj.new_rule_key(),
            macro_name: a.req("macro").into(),
            variant: a.str("variant").unwrap_or("").into(),
            values: a.str("values").unwrap_or("").into(),
            condition: a.str("condition").unwrap_or("").into(),
        };
        prj.configuration.rules.push(rule);
        configuration(prj)
    })
}

fn delete_rule(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let cfg = &mut prj.configuration;
        let n = a.int("number").unwrap_or(0);
        if n < 1 || n as usize > cfg.rules.len() {
            return Err(crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No rule {}", n)));
        }
        cfg.rules.remove(n as usize - 1);
        configuration(prj)
    })
}

fn list_macro_boxes(prj: &Project, _: &Args) -> Result<Value, String> {
    let boxes: Vec<Value> = openecraft_core::macro_boxes::all(prj)
        .into_iter()
        .map(|(pi, b)| {
            let ids = openecraft_core::macro_boxes::live_items(&prj.pages[pi], b);
            json!({
                "id": b.id, "page": prj.pages[pi].name, "macro": b.name, "variant": b.variant, "representation": b.representation, "version": b.data.version, "source_project": b.data.source_project,
                "reference": b.data.reference, "description": b.description, "values": b.values, "items": ids.len(), "ids": ids,
            })
        })
        .collect();
    Ok(Value::Array(boxes))
}

/// The rule of a generated page, or its component of a configuration, with what it was generated from.
fn source_json(prj: &Project, page: &Page, b: &MacroBox) -> Value {
    let by = b.made_by.clone().unwrap_or_default();
    if by.instance != 0 {
        let name = prj.configuration.instance(by.instance).map(|i| &i.name);
        return json!({
            "instance": by.instance, "configuration": name, "path": by.path,
            "page": page.name, "macro": b.name, "variant": b.variant, "values": b.values,
        });
    }
    json!({
        "rule": by.path, "number": prj.configuration.rule(&by).map(|(n, _)| n),
        "page": page.name, "macro": b.name, "variant": b.variant, "values": b.values,
    })
}

fn made_by(prj: &Project, a: &Args) -> Result<Value, String> {
    let sources = |found: Vec<(&Page, &MacroBox)>| found.into_iter().map(|(p, b)| source_json(prj, p, b)).collect::<Vec<_>>();
    let not_found = |e: String| crate::coded(crate::ErrorKind::NotFound, e);
    match (a.str("page"), a.int("id"), a.str("device"), a.str("rule")) {
        (Some(name), None, None, None) => {
            let page = &prj.pages[common::page_index(prj, name)?];
            Ok(json!({ "page": page.name, "generated": page.generated, "made_by": sources(page.generated_box().map(|b| (page, b)).into_iter().collect()) }))
        }
        (None, Some(id), None, None) => {
            let found = u64::try_from(id).ok().and_then(|id| config::made_by(prj, id)).ok_or_else(|| not_found(tr_fmt!("No item with id {}", id)))?;
            Ok(json!({ "id": id, "made_by": sources(found.into_iter().collect()) }))
        }
        (None, None, Some(tag), None) => {
            let tag = tag.trim();
            let on = |p: &Page, b: Option<&MacroBox>| p.symbols.iter().any(|s| s.tag == tag && b.is_none_or(|b| b.generated_items().contains(&s.id)));
            if !prj.pages.iter().any(|p| on(p, None)) && !prj.unplaced_tags().any(|t| t == tag) {
                return Err(not_found(tr_fmt!("No device {}", tag)));
            }
            let found = prj.pages.iter().filter_map(|p| p.generated_box().map(|b| (p, b))).filter(|(p, b)| on(p, Some(b))).collect();
            Ok(json!({ "device": tag, "made_by": sources(found) }))
        }
        (None, None, None, Some(key)) => {
            let key = key.trim();
            let of_rule = |b: &MacroBox| b.made_by.as_ref().is_some_and(|by| by.instance == 0 && by.path == key);
            let found: Vec<(&Page, &MacroBox)> = prj.pages.iter().filter_map(|p| p.generated_box().map(|b| (p, b))).filter(|(_, b)| of_rule(b)).collect();
            let number = prj.configuration.rules.iter().position(|r| r.key == key && !key.is_empty()).map(|i| i + 1);
            if found.is_empty() && number.is_none() {
                return Err(not_found(tr_fmt!("No rule {}", key)));
            }
            let mut devices: Vec<&str> = found.iter().flat_map(|(p, b)| p.symbols.iter().filter(|s| !s.tag.is_empty() && b.generated_items().contains(&s.id))).map(|s| s.tag.as_str()).collect();
            devices.sort_by(|a, b| openecraft_core::model::natural_cmp(a, b));
            devices.dedup();
            let pages: Vec<Value> = found.iter().map(|(p, b)| json!({ "page": p.name, "id": p.id, "macro": b.name, "variant": b.variant, "values": b.values, "items": live_items(p, b) })).collect();
            Ok(json!({ "rule": key, "number": number, "pages": pages, "devices": devices }))
        }
        _ => Err(openecraft_i18n::tr("Give one of page, id, device and rule").into()),
    }
}

/// The configuration the parameter `instance` names; names can repeat after a merge.
fn instance_id(prj: &Project, a: &Args) -> Result<u64, String> {
    let key = a.req("instance").trim();
    let list = &prj.configuration.instances;
    let named: Vec<u64> = list.iter().filter(|i| i.name == key).map(|i| i.id).collect();
    match named[..] {
        [id] => Ok(id),
        [] => list.iter().map(|i| i.id).find(|id| id.to_string() == key).ok_or_else(|| crate::coded(crate::ErrorKind::NotFound, tr_fmt!("No configuration {}", key))),
        _ => Err(tr_fmt!("Several configurations are named {}: give the id", key)),
    }
}

fn instance_json(prj: &Project, i: &ConfigInstance) -> Value {
    let section = openecraft_core::sections::get(prj, i.section).map(|s| openecraft_core::sections::full_number(prj, s.id)).unwrap_or_default();
    let (on, errors) = match instances::tree(prj, i) {
        Err(e) => (0, vec![json!({ "path": "", "error": e })]),
        Ok(tree) => {
            let failed = tree.iter().filter_map(|n| if let State::Failed(e) = &n.state { Some(json!({ "path": n.path, "error": e })) } else { None }).collect();
            (tree.iter().filter(|n| n.state == State::On && !n.path.is_empty()).count(), failed)
        }
    };
    json!({ "id": i.id, "name": i.name, "macro": i.macro_name, "values": i.values, "structure": i.structure, "section": section, "pins": i.pins, "components": on, "errors": errors })
}

/// The macro library of the parameter `library`; an empty one without it.
fn library(a: &Args) -> Result<MacroLibrary, String> {
    a.str("library").filter(|l| !l.trim().is_empty()).map_or_else(|| Ok(MacroLibrary::default()), MacroLibrary::from_json)
}

fn convert_configurator(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let done = convert::convert(prj, &library(a)?, a.str("name"))?;
    let name = prj.configuration.instance(done.instance).map(|i| &i.name);
    let renamed: Vec<Value> = done.renamed.iter().map(|(option, parameter)| json!({ "option": option, "parameter": parameter })).collect();
    Ok(json!({ "instance": done.instance, "name": name, "renamed": renamed, "kept_options": done.kept_options, "pages": made_json(&done.pages), "outdated": made_json(&done.outdated) }))
}

fn create_config_instance(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = instances::create(prj, &library(a)?, a.req("name"), a.req("macro"))?;
    set_given(prj, id, a)
}

/// Gives the configuration `id` what the parameters `values`, `structure` and `section` say.
fn set_given(prj: &mut Project, id: u64, a: &Args) -> Result<Value, String> {
    let section = a.str("section").map(|number| common::section_id(prj, number)).transpose()?;
    instances::set_values(prj, id, &given_values(a, "values")?, &given_values(a, "structure")?)?;
    let i = prj.configuration.instances.iter_mut().find(|i| i.id == id);
    let i = i.map(|i| {
        i.section = section.unwrap_or(i.section);
        i.clone()
    });
    Ok(instance_json(prj, &i.unwrap_or_default()))
}

fn pin_component(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = instance_id(prj, a)?;
    let pin = match a.req("pin") {
        "on" => Some(Pin::On),
        "off" => Some(Pin::Off),
        "detached" => Some(Pin::Detached),
        _ => None,
    };
    instances::pin(prj, id, a.req("path").trim(), pin)?;
    Ok(instance_json(prj, &prj.configuration.instance(id).cloned().unwrap_or_default()))
}

fn generate_configuration(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let id = instance_id(prj, a)?;
    let replace = objects(prj, a, "replace")?;
    pages::generate_replacing(prj, id, &Default::default(), &replace).map(|run| run_json(id, &run, false))
}

fn plan_configuration(prj: &Project, a: &Args) -> Result<Value, String> {
    let id = instance_id(prj, a)?;
    let replace = objects(prj, a, "replace")?;
    pages::plan(prj, id, &Default::default(), &replace).map(|run| run_json(id, &run, true))
}

/// The objects the list `name` gives: ids, or entries of `conflicts`.
fn objects(prj: &Project, a: &Args, name: &str) -> Result<BTreeSet<Object>, String> {
    let list = a.value(name).and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .map(|v| {
            let child = v.get("child").filter(|child| !child.is_null());
            match (v.as_u64().or_else(|| v.get("id")?.as_u64()), child) {
                (Some(id), None) => pages::object(prj, id),
                (Some(page), Some(Value::String(child))) => Ok(Object { page, child: Some(child.clone()) }),
                _ => Err(tr_fmt!("{} is no id and no entry of conflicts", v)),
            }
        })
        .collect()
}

fn detach_generated(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let objects = objects(prj, a, "objects")?;
    if objects.is_empty() {
        return Err(tr_fmt!("Missing parameter: {}", "objects"));
    }
    let out = pages::detach(prj, &objects, &Default::default())?;
    let shown = |(m, keys): &Detached| json!({ "path": m.path, "page": m.page, "id": m.id, "children": keys });
    Ok(json!({ "detached": out.iter().map(shown).collect::<Vec<_>>() }))
}

/// Something that was replaced, with what it was.
fn replaced_json(r: &Replaced) -> Value {
    let (kind, child, item) = match &r.lost {
        Lost::Page => ("page", None, None),
        Lost::Child(key, item) => ("child", Some(key), *item),
        Lost::Item(id) => ("item", None, Some(*id)),
        Lost::Data => ("data", None, None),
    };
    json!({ "path": r.made.path, "page": r.made.page, "id": r.made.id, "kind": kind, "child": child, "item": item, "name": r.name, "was": r.was })
}

fn made_json(made: &[Made]) -> Vec<Value> {
    made.iter().map(|m| json!({ "path": m.path, "page": m.page, "id": m.id })).collect()
}

fn run_json(id: u64, run: &Run, dry: bool) -> Value {
    let mut conflicts: Vec<Value> = run.conflicts.iter().map(|(m, reason)| json!({ "path": m.path, "page": m.page, "id": m.id, "reason": reason })).collect();
    conflicts.extend(run.edits.iter().map(|e| json!({ "path": e.made.path, "page": e.made.page, "id": e.made.id, "child": e.child, "item": e.item, "name": e.name, "reason": e.reason() })));
    let errors: Vec<Value> = run.errors.iter().map(|(path, e)| json!({ "path": path, "error": e })).collect();
    json!({
        "instance": id, "inserted": made_json(&run.inserted), "changed": made_json(&run.changed), "deleted": made_json(&run.deleted),
        "conflicts": conflicts, "replaced": run.replaced.iter().map(replaced_json).collect::<Vec<_>>(), "kept_devices": run.kept_devices, "errors": errors, "dry_run": dry
    })
}

fn show_component_tree(prj: &Project, a: &Args) -> Result<Value, String> {
    if a.str("instance").is_some() {
        if ["macro", "name", "values"].iter().any(|p| a.value(p).is_some()) {
            return Err(openecraft_i18n::tr("Give either instance or macro, name and values").into());
        }
        let i = prj.configuration.instance(instance_id(prj, a)?).cloned().unwrap_or_default();
        return Ok(tree_json(&i.macro_name, &instances::tree(prj, &i)?));
    }
    let lib = MacroLibrary::from_json(a.str("macro").ok_or_else(|| tr_fmt!("Missing parameter: {}", "macro"))?)?;
    // As a configuration finds them, the macro itself too.
    let find = |name: &str| macros::find(prj, &lib, name);
    let root = match a.str("name").and_then(|name| find(name.trim())) {
        Some(m) => m,
        None => {
            let name = lib.pick(a.str("name"), "")?.name;
            find(&name).ok_or_else(|| tr_fmt!("No macro named {}", name))?
        }
    };
    let mut values = Values::new();
    for (name, value) in a.value("values").and_then(Value::as_object).into_iter().flatten() {
        if !root.takes(name) {
            return Err(tr_fmt!("{} is no parameter of the macro", name));
        }
        values.insert(name.clone(), input_text(value)?.unwrap_or_default());
    }
    let tree = component_tree(&find, root, &values)?;
    Ok(tree_json(&root.name, &tree))
}

fn tree_json(name: &str, tree: &[Node]) -> Value {
    let shown = |n: &Node| {
        let (state, error) = match &n.state {
            State::On => ("on", None),
            State::Off => ("off", None),
            State::Failed(e) => ("error", Some(e)),
        };
        let mut values = n.given.clone();
        values.extend(n.completed.values.clone());
        json!({ "path": n.path, "macro": n.macro_name, "values": values, "structure": n.structure, "page": n.page, "state": state, "error": error, "pin": n.pin })
    };
    json!({ "macro": name, "components": tree.iter().map(shown).collect::<Vec<_>>() })
}

#[cfg(test)]
mod tests;
