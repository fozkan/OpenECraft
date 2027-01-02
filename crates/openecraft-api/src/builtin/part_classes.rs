//! The classes of parts in a classification system and the import of BMEcat catalogs with the schemes of the project
//! (roadmap F13.14, library kind `parts_import_scheme`). The program has no classes of its own: they come from the
//! catalog or from a list of the user.

use super::CtxSpec;
use crate::params::{optional, param, Args, Kind, Param};
use crate::{coded, Ctx, ErrorKind};
use openecraft_core::model::parts_import_scheme::{self as schemes, PartsImportScheme, KIND};
use openecraft_core::model::Project;
use openecraft_core::parts::classes::{ClassTree, PartClass};
use openecraft_core::parts::{self, CatalogOptions};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

/// Most classes or parts an answer lists.
const LISTED: usize = 200;

const CLASSES: Param = optional("classes", Kind::Str, tr_const!("The classes to choose from: the content of a BMEcat catalog that brings a classification system, or of a CSV list with the columns code, name and parent or level, and system if it has a name")).no_file();
const SCHEME: Param = optional("scheme", Kind::Str, tr_const!("Name of the parts import scheme"));

pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_parts_import_schemes",
        help: tr_const!("Lists the schemes BMEcat catalogs are imported with: the suppliers each is for, the part numbers, where the features of a product go and the product groups of the classes"),
        params: &[],
        run: |c, _| Ok(list(c.project())),
    },
    CtxSpec {
        name: "set_parts_import_scheme",
        help: tr_const!("Adds or changes a parts import scheme, a library item; what is not given stays. The next catalog of a supplier it names is imported with it"),
        params: &[
            param("name", Kind::Str, tr_const!("Name of the scheme")),
            optional("suppliers", Kind::List, tr_const!("The suppliers whose catalogs are imported with the scheme by themselves, with * and ?. Empty: every catalog no other scheme names")),
            optional("system", Kind::Str, tr_const!("The beginning of the name of the classification system the class is taken from. Empty: ECLASS, else the first a product has")),
            optional("class", Kind::Str, tr_const!("The code of the class of the products without one")),
            optional("prefix", Kind::Str, tr_const!("The first part of the part numbers. Empty: made of the name of the manufacturer")),
            optional("number", Kind::Str, tr_const!("The pattern of the part numbers, with {prefix}, {type}, {order} and {class}. Empty: the prefix and the type number with a dot between")),
            optional("features", Kind::List, tr_const!("Where features go: [{\"feature\": code or description, \"property\": a property such as part.width or the name of a line of the technical data, \"pattern\": text with {value}, {unit} and {feature}}]")),
            optional("groups", Kind::List, tr_const!("Product groups of classes and the classes below them: [{\"class\": code with * and ?, \"group\": product group, \"subgroup\": product subgroup}]")),
            optional("remove", Kind::Bool, tr_const!("Remove the scheme instead")),
        ],
        run: |c, a| c.beside_pages().edit(|p| set(p, a)),
    },
    CtxSpec {
        name: "import_catalog_parts",
        help: tr_const!("Reads the products of a BMEcat catalog into the parts of the project, with the import scheme given or else the one for its supplier. A part the project has takes the values of the catalog; with dry_run nothing changes"),
        params: &[
            param("text", Kind::Str, tr_const!("The content of the BMEcat catalog")).no_file(),
            SCHEME,
            optional("class", Kind::Str, tr_const!("Code of the class every product gets, one of the classes of the catalog or of classes (default: the class of each product)")),
            CLASSES,
            optional("parts", Kind::List, tr_const!("Only the products with these part numbers (default: all)")),
            optional("dry_run", Kind::Bool, tr_const!("Only list what the import would bring (default: false)")),
        ],
        run: import,
    },
    CtxSpec {
        name: "list_part_classes",
        help: tr_const!("Lists the classes of a classification system: those at the top, those below one or those with a text in the code or name, at most 200. Nothing is stored"),
        params: &[
            param("classes", Kind::Str, tr_const!("The classes to choose from: the content of a BMEcat catalog that brings a classification system, or of a CSV list with the columns code, name and parent or level, and system if it has a name")).no_file(),
            optional("parent", Kind::Str, tr_const!("Code of the class whose classes are listed (default: those at the top)")),
            optional("find", Kind::Str, tr_const!("Only the classes with this text in the name or at the beginning of the code, of every level")),
        ],
        run: |_, a| list_classes(a),
    },
    CtxSpec {
        name: "set_part_class",
        help: tr_const!("Gives parts of the project a class of a classification system and, with a scheme, its product group; an empty class removes it"),
        params: &[
            param("parts", Kind::List, tr_const!("Part numbers")),
            param("class", Kind::Str, tr_const!("Code of the class")),
            optional("name", Kind::Str, tr_const!("Name of the class (default: that of the list)")),
            optional("system", Kind::Str, tr_const!("Name of the classification system (default: that of the list)")),
            CLASSES,
            SCHEME,
        ],
        run: set_class,
    },
];

fn list(prj: &Project) -> Value {
    let all = schemes::schemes(prj).into_iter().map(|s| {
        let mut out = json!(s);
        out["standard"] = json!(prj.resolve(KIND, &s.name).map(|r| r.standard));
        out
    });
    json!({ "schemes": all.collect::<Vec<_>>() })
}

/// The text parameter `name`, none when it is empty.
fn given<'a>(a: &'a Args, name: &str) -> Option<&'a str> {
    a.str(name).map(str::trim).filter(|t| !t.is_empty())
}

/// The list parameter `name` read as `T`, none when it is not given.
fn rules<T: serde::de::DeserializeOwned>(a: &Args, name: &str) -> Result<Option<Vec<T>>, String> {
    let given = a.value(name).filter(|v| !v.is_null()).cloned();
    given.map(|v| serde_json::from_value(v).map_err(|e| tr_fmt!("{} cannot be read: {}", name, e))).transpose()
}

fn set(prj: &mut Project, a: &Args) -> Result<Value, String> {
    let name = a.req("name").trim();
    if a.flag("remove") {
        schemes::remove(prj, name)?;
        return Ok(list(prj));
    }
    let mut scheme = prj.library_parts_import_scheme(name).cloned().unwrap_or_else(|| PartsImportScheme { name: name.into(), ..Default::default() });
    for (key, own) in [("system", &mut scheme.system), ("class", &mut scheme.class), ("prefix", &mut scheme.prefix), ("number", &mut scheme.number)] {
        if let Some(text) = a.str(key) {
            *own = text.trim().to_string();
        }
    }
    if let Some(suppliers) = rules(a, "suppliers")? {
        scheme.suppliers = suppliers;
    }
    if let Some(features) = rules(a, "features")? {
        scheme.features = features;
    }
    if let Some(groups) = rules(a, "groups")? {
        scheme.groups = groups;
    }
    schemes::set(prj, scheme)?;
    Ok(list(prj))
}

/// The scheme the parameter `scheme` names.
fn scheme_asked(prj: &Project, a: &Args) -> Result<Option<PartsImportScheme>, String> {
    let Some(name) = given(a, "scheme") else { return Ok(None) };
    prj.library_parts_import_scheme(name).cloned().map(Some).ok_or_else(|| coded(ErrorKind::NotFound, tr_fmt!("The project has no parts import scheme {}", name)))
}

/// The classes of the parameter `classes`.
fn classes_asked(a: &Args) -> Result<Option<ClassTree>, String> {
    given(a, "classes").map(|text| ClassTree::from_text(text).map_err(|e| tr_fmt!("The classes cannot be read: {}", e))).transpose()
}

/// The part numbers of the parameter `parts`.
fn numbers(a: &Args) -> Result<Option<Vec<String>>, String> {
    let list: Option<Vec<String>> = rules(a, "parts")?;
    Ok(list.map(|l| l.iter().map(|n| n.trim().to_string()).collect()))
}

fn import(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let text = a.req("text");
    if !parts::is_bmecat(text) {
        return Err(tr("The text is no BMEcat catalog").to_string());
    }
    let asked = scheme_asked(ctx.project(), a)?;
    let all: Vec<PartsImportScheme> = schemes::schemes(ctx.project()).into_iter().cloned().collect();
    let options = CatalogOptions { scheme: asked.as_ref(), schemes: &all, class: given(a, "class").unwrap_or_default(), tree: classes_asked(a)? };
    let mut read = parts::read_catalog(text, options).map_err(|e| tr_fmt!("The catalog cannot be read: {}", e))?;
    if let Some(only) = numbers(a)? {
        if let Some(gone) = only.iter().find(|n| !read.parts.iter().any(|p| p.number == **n)) {
            return Err(coded(ErrorKind::NotFound, tr_fmt!("The catalog has no part {}", gone)));
        }
        read.parts.retain(|p| only.contains(&p.number));
    }
    let mut known: std::collections::HashSet<String> = ctx.project().parts.iter().map(|p| p.number.clone()).collect();
    let listed: Vec<Value> = read.parts.iter().take(LISTED).map(|p| json!({ "part": p.number, "description": p.description, "class": p.class, "group": p.group, "subgroup": p.subgroup, "in_project": known.contains(p.number.as_str()) })).collect();
    let replaced = read.parts.iter().filter(|p| known.contains(p.number.as_str())).count();
    let out = json!({ "scheme": read.scheme, "parts": listed, "count": read.parts.len(), "replaced": replaced, "classes_error": read.tree_error });
    if !a.flag("dry_run") {
        let scheme = asked.as_ref().or_else(|| all.iter().find(|s| s.name == read.scheme));
        ctx.edit(|prj| {
            for part in &read.parts {
                if known.insert(part.number.clone()) {
                    prj.parts.push(part.clone());
                } else if scheme.is_some() {
                    parts::refresh_from_catalog(prj, part, scheme, read.tree.as_ref());
                } else {
                    parts::refresh_in_project(prj, part);
                }
            }
            Ok(())
        })?;
    }
    Ok(out)
}

fn unknown_class(code: &str) -> String {
    coded(ErrorKind::NotFound, tr_fmt!("There is no class {}", code))
}

fn list_classes(a: &Args) -> Result<Value, String> {
    let tree = classes_asked(a)?.ok_or_else(|| tr("There are no classes").to_string())?;
    let found: Vec<usize> = match (given(a, "find"), given(a, "parent")) {
        (Some(text), _) => tree.search(text).collect(),
        (None, Some(code)) => tree.find(code).and_then(|i| tree.at(i)).ok_or_else(|| unknown_class(code))?.children.clone(),
        (None, None) => tree.roots.clone(),
    };
    let listed: Vec<Value> = found
        .iter()
        .take(LISTED)
        .filter_map(|i| {
            let class = tree.at(*i)?;
            let path: Vec<&str> = tree.path(*i).into_iter().map(|c| c.code.as_str()).collect();
            Some(json!({ "code": class.code, "name": class.name, "path": path, "below": class.children.len() }))
        })
        .collect();
    Ok(json!({ "system": tree.system, "count": found.len(), "classes": listed }))
}

fn set_class(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let (code, tree) = (a.req("class").trim(), classes_asked(a)?);
    let scheme = scheme_asked(ctx.project(), a)?;
    let mut class = match &tree {
        _ if code.is_empty() => PartClass::default(),
        Some(tree) => tree.find(code).and_then(|i| tree.class(i)).ok_or_else(|| unknown_class(code))?,
        None => PartClass { code: code.to_string(), ..Default::default() },
    };
    if !code.is_empty() {
        for (key, own) in [("name", &mut class.name), ("system", &mut class.system)] {
            if let Some(text) = given(a, key) {
                *own = text.to_string();
            }
        }
    }
    let numbers = numbers(a)?.unwrap_or_default();
    ctx.edit(|prj| {
        let mut out = Vec::new();
        for number in &numbers {
            if !prj.parts.iter().any(|p| p.number == *number) {
                return Err(super::devices::unknown_part(Some(prj), number, None));
            }
            let part = parts::part_to_edit(prj, number).expect("checked above");
            parts::parts_import::assign_class(part, class.clone(), tree.as_ref(), scheme.as_ref());
            out.push(json!({ "part": number, "class": part.class, "group": part.group, "subgroup": part.subgroup }));
        }
        Ok(json!({ "parts": out }))
    })
}

#[cfg(test)]
mod tests;
