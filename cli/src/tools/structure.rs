//! Structure tools (IEC 81346): structure management with the defined identifiers,
//! project-wide renaming, templates and work areas; the letter codes of the device
//! tags, whose schemes come from the plugins.

use super::{edit_copy, optional, Args, Kind, Tool};
use crate::session::Session;
use openecraft_core::letter_codes;
use openecraft_core::structure::{self, Structures};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "letter_schemes",
        help: tr_const!("Lists the schemes of letter codes for device tags (IEC 81346-2 and those of plugins) and the one of the project; with scheme, chooses the one new devices get and the check compares the tags with"),
        params: &[
            optional("scheme", Kind::Str, tr_const!("Name of the scheme to choose; none = the letters of the symbols, unchecked")),
            optional("convert", Kind::Bool, tr_const!("Rename the devices whose letters do not fit the scheme")),
            optional("codes", Kind::Bool, tr_const!("Also list the code of every object class")),
            optional(openecraft_api::START_REVISION, Kind::Bool, tr_const!("Starts the next revision when the change would edit released pages: they are unlocked and the revision keeps what they look like now")),
        ],
        needs_project: false,
        run: letter_schemes,
    },
    Tool {
        name: "list_structure_templates",
        help: tr_const!("Lists the built-in structure templates"),
        params: &[],
        needs_project: false,
        run: list_templates,
    },
    Tool {
        name: "apply_structure_template",
        help: tr_const!("Applies a structure template: the aspects of the pages, its identifiers and the codes of its page aspects (document kinds)"),
        params: &[
            optional("template", Kind::Str, tr_const!("Name of a built-in template (list_structure_templates)")).no_file(),
            optional("path", Kind::Str, tr_const!("Template file written by export_structure_template")),
        ],
        needs_project: true,
        run: apply_template,
    },
    Tool {
        name: "export_structure_template",
        help: tr_const!("Writes the structure management (aspects, identifiers, codes of the page aspects, page tree, work areas) as a template file"),
        params: &[optional("path", Kind::Str, tr_const!("Output file; without it the content is returned"))],
        needs_project: true,
        run: export_template,
    },
];

fn letter_schemes(s: &mut Session, a: &Args) -> Result<Value, String> {
    match a.str("scheme") {
        Some(_) => set_letter_scheme(s, a),
        None => list_letter_schemes(s, a),
    }
}

fn list_letter_schemes(s: &mut Session, a: &Args) -> Result<Value, String> {
    let codes = a.flag("codes");
    let list: Vec<Value> = s
        .plugins
        .letter_schemes()
        .map(|l| {
            let mut v = json!({ "name": l.name, "title": letter_codes::title(l), "description": letter_codes::description(l), "one_letter": l.one_letter });
            if codes {
                v["codes"] = json!(l.codes);
                if !l.classes.is_empty() {
                    v["classes"] = json!(l.classes);
                }
            }
            v
        })
        .collect();
    let current = s.project().ok().and_then(|p| p.structures.letters.as_ref().map(|l| l.name.clone()));
    let classes: Vec<(String, String)> = match s.project() {
        Ok(prj) => letter_codes::classes(prj),
        Err(_) => letter_codes::CLASSES.iter().map(|c| (c.0.to_string(), letter_codes::class_title(c.0))).collect(),
    };
    let classes: Vec<Value> = classes.into_iter().map(|(class, title)| json!({ "class": class, "title": title })).collect();
    Ok(json!({ "schemes": list, "project": current, "classes": if codes { json!(classes) } else { Value::Null } }))
}

fn set_letter_scheme(s: &mut Session, a: &Args) -> Result<Value, String> {
    let name = a.str("scheme").map(str::trim).unwrap_or_default().to_string();
    if name.is_empty() || name == "none" {
        edit_copy(s, "set_letter_scheme", |prj| {
            prj.structures.letters = None;
            Ok(())
        })?;
        return Ok(json!({ "scheme": Value::Null }));
    }
    let scheme = s.plugins.letter_scheme(&name).cloned().ok_or_else(|| tr_fmt!("Unknown letter code scheme: {}", name))?;
    let convert = a.flag("convert");
    let (start, date) = (a.flag(openecraft_api::START_REVISION), crate::tools::today());
    let renamed = edit_copy(s, "set_letter_scheme", |prj| {
        if convert {
            openecraft_core::revision::change_in_next_revision(prj, start, &date, |prj| letter_codes::convert(prj, &scheme))
        } else {
            prj.structures.letters = Some(letter_codes::stored(&scheme));
            Ok(Vec::new())
        }
    })?;
    let issues = letter_codes::problems(s.project()?).len();
    let renamed: Vec<Value> = renamed.into_iter().map(|(from, to)| json!({ "from": from, "to": to })).collect();
    Ok(json!({ "scheme": name, "title": letter_codes::title(&scheme), "renamed": renamed, "not_fitting": issues }))
}

fn list_templates(_: &mut Session, _: &Args) -> Result<Value, String> {
    let list = structure::TEMPLATES.iter().map(|t| {
        json!({
            "name": t.name,
            "aspects": t.aspects.iter().map(|a| a.key()).collect::<Vec<_>>(),
            "identifiers": t.entries.iter().map(|(a, id, _)| a.format(id)).chain(t.codes.iter().filter_map(|(k, id, _)| structure::page_aspect(k).map(|k| k.format(id)))).collect::<Vec<_>>(),
        })
    });
    Ok(Value::Array(list.collect()))
}

fn apply_template(s: &mut Session, a: &Args) -> Result<Value, String> {
    let added = match (a.str("template"), a.str("path")) {
        (Some(name), None) => {
            let t = structure::template(name).ok_or_else(|| tr_fmt!("Unknown structure template: {}", name))?;
            edit_copy(s, "apply_structure_template", |prj| Ok(structure::apply_template(&mut prj.structures, t)))?
        }
        (None, Some(path)) => {
            let text = std::fs::read_to_string(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
            let file = Structures::from_json(&text)?;
            edit_copy(s, "apply_structure_template", |prj| Ok(prj.structures.merge(&file)))?
        }
        _ => return Err(tr("Give either template or path").into()),
    };
    let prj = s.project()?;
    Ok(json!({ "added": added, "aspects": prj.structures.aspect_keys() }))
}

fn export_template(s: &mut Session, a: &Args) -> Result<Value, String> {
    let content = s.project()?.structures.to_json();
    match a.str("path") {
        Some(path) => {
            std::fs::write(path, &content).map_err(|e| tr_fmt!("Cannot write {}: {}", path, openecraft_i18n::io_error(&e)))?;
            Ok(json!({ "path": path, "bytes": content.len() }))
        }
        None => serde_json::from_str(&content).map_err(|e| e.to_string()),
    }
}

#[cfg(test)]
mod tests;
