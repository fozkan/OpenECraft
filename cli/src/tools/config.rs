//! Configurator tools: options, rules, macro library files (saving, listing and removing
//! macros) and generating pages from them.

use super::{edit_copy, optional, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_core::config::{self};
use openecraft_core::preplanning;
use openecraft_core::macros::{self, Macro, MacroExt, MacroLibrary, FIRST_VARIANT};
use openecraft_core::model::Project;
use openecraft_dxf::dxf_import::DrawingClip;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "generate_pages",
        help: tr_const!("Generates the pages of the configurator rules whose condition holds: a generated page whose rule still gives the same stays as it is, the others are replaced or removed"),
        params: &[param("macros", Kind::Str, tr_const!("Macro library file (JSON, exported by the editor)"))],
        needs_project: true,
        run: generate_pages,
    },
    Tool {
        name: "export_settings",
        help: tr_const!("Writes the settings of the project (wire numbering, potentials, wire defaults and colours, marking, hose defaults, cross references, check scheme) to a file"),
        params: &[param("path", Kind::Str, tr_const!("Output file (JSON)"))],
        needs_project: true,
        run: export_settings,
    },
    Tool {
        name: "import_settings",
        help: tr_const!("Takes the settings a settings scheme file carries"),
        params: &[param("path", Kind::Str, tr_const!("Settings scheme file (JSON)"))],
        needs_project: true,
        run: import_settings,
    },
    Tool {
        name: "set_setting_level",
        help: tr_const!("Sets a setting for every project on this computer: in the settings file of the user, the workstation or the company (OPENECRAFT_COMPANY_SETTINGS); a project's own value wins, except for settings of this computer"),
        params: &[
            param("key", Kind::Str, tr_const!("Key of the setting, e.g. project.warn_moved or warn_moved")),
            param("value", Kind::Str, tr_const!("The value; empty removes the value of the level")),
            param("level", Kind::Str, tr_const!("user, workstation or company")),
        ],
        needs_project: false,
        run: set_setting_level,
    },
    Tool {
        name: "import_plot_styles",
        help: tr_const!("Takes a plot style table (AutoCAD .ctb or .stb) for the PDF, SVG and HTML output of the project"),
        params: &[param("path", Kind::Str, tr_const!("Plot style table file (CTB or STB)"))],
        needs_project: true,
        run: import_plot_styles,
    },
    Tool {
        name: "export_check_scheme",
        help: tr_const!("Writes the check scheme of the project (checks switched off, message levels) to a file"),
        params: &[param("path", Kind::Str, tr_const!("Output file (JSON)"))],
        needs_project: true,
        run: export_check_scheme,
    },
    Tool {
        name: "import_check_scheme",
        help: tr_const!("Takes the checks switched off and the message levels of a check scheme file into a check scheme of the project, which the project then uses"),
        params: &[param("path", Kind::Str, tr_const!("Check scheme file (JSON)")), optional("name", Kind::Str, tr_const!("Name of the check scheme (default: the one the project uses)"))],
        needs_project: true,
        run: import_check_scheme,
    },
    Tool {
        name: "update_macro_boxes",
        help: tr_const!("Replaces the content of the macro boxes whose macro changed in a macro library file"),
        params: &[
            param("macros", Kind::Str, tr_const!("Macro library file (JSON, exported by the editor)")),
            optional("name", Kind::Str, tr_const!("Only the boxes of this macro (default: of every macro)")),
            optional("scheme", Kind::Str, tr_const!("Only the boxes this update scheme takes")),
        ],
        needs_project: true,
        run: update_macro_boxes,
    },
    Tool {
        name: "save_macro",
        help: tr_const!("Saves items of a page or the whole page with the project data they use as a macro or a variant of one in a macro library file"),
        params: &[
            param("macros", Kind::Str, tr_const!("Macro library file (JSON; created if missing)")),
            param("page", Kind::Str, tr_const!("Page name as shown by list_pages")),
            optional("ids", Kind::Ids, tr_const!("Item ids (default: the whole page)")),
            optional("pages", Kind::Str, openecraft_api::builtin::drawing::MACRO_PAGES_HELP),
            param("name", Kind::Str, tr_const!("Macro name")),
            optional("variant", Kind::Str, tr_const!("Variant (default A): another variant of a macro of this name")),
            optional("category", Kind::Str, tr_const!("Category; \" / \" separates its levels, e.g. Motors / Star-delta")),
            optional("description", Kind::Str, tr_const!("Description (for a whole page: default the page description)")),
            optional("version", Kind::Str, tr_const!("Version of the macro, e.g. 1.2")),
            optional("source_project", Kind::Str, tr_const!("Project the macro was made in")),
            optional("reference", Kind::Str, tr_const!("Source of the macro, e.g. a drawing number")),
            optional("handle_x", Kind::Num, openecraft_api::builtin::drawing::HANDLE_X_HELP),
            optional("handle_y", Kind::Num, openecraft_api::builtin::drawing::HANDLE_Y_HELP),
        ],
        needs_project: true,
        run: save_macro,
    },
    Tool {
        name: "macro_from_drawing",
        help: tr_const!("Makes a DXF or DWG drawing a macro, or a variant of one, in a macro library file: its graphics and texts on the layers of the drawing, blocks as graphics"),
        params: &[
            param("macros", Kind::Str, tr_const!("Macro library file (JSON; created if missing)")),
            param("path", Kind::Str, tr_const!("DXF or DWG file")),
            optional("name", Kind::Str, tr_const!("Macro name (default: the file name without its extension)")).no_file(),
            optional("variant", Kind::Str, tr_const!("Variant (default A): another variant of a macro of this name")),
            optional("category", Kind::Str, tr_const!("Category; \" / \" separates its levels, e.g. Motors / Star-delta")),
            optional("description", Kind::Str, tr_const!("Description of the macro")),
            optional("version", Kind::Str, tr_const!("Version of the macro, e.g. 1.2")),
            optional("source_project", Kind::Str, tr_const!("Project the macro was made in")),
            optional("reference", Kind::Str, tr_const!("Source of the macro, e.g. a drawing number (default for a new macro: the file name)")).no_file(),
            optional("scale", Kind::Num, tr_const!("Scale of the drawing (default 1: its own size)")),
            optional("handle_x", Kind::Num, tr_const!("Insertion handle, the point of the scaled drawing that comes to x and y when the macro is inserted: x in mm from its top left corner (default: that corner)")),
            optional("handle_y", Kind::Num, openecraft_api::builtin::drawing::HANDLE_Y_HELP),
        ],
        needs_project: false,
        run: macro_from_drawing,
    },
    Tool {
        name: "list_macros",
        help: tr_const!("Lists the macros of a macro library file with their item number, kind, variants and placeholders"),
        params: &[param("macros", Kind::Str, tr_const!("Macro library file (JSON, exported by the editor)"))],
        needs_project: false,
        run: list_macros,
    },
    Tool {
        name: "set_macro_number",
        help: tr_const!("Gives a macro of a macro library file an item number of its own, in place of the one its category and name give"),
        params: &[
            param("macros", Kind::Str, tr_const!("Macro library file (JSON, exported by the editor)")),
            param("name", Kind::Str, tr_const!("Macro name")),
            param("number", Kind::Str, tr_const!("Item number, segments joined by dots, e.g. 1.10.20; empty: takes it back")),
        ],
        needs_project: false,
        run: set_macro_number,
    },
    Tool {
        name: "move_macro_tree_entry",
        help: tr_const!("Moves a macro or a category of a macro library file among the entries of its category in the macro tree; only sort keys change, no name or item number. Answers with the entries of the category in their order"),
        params: &[
            param("macros", Kind::Str, tr_const!("Macro library file (JSON, exported by the editor)")),
            param("entry", Kind::Str, tr_const!("The category path of the entry and, for a macro, its name, joined by dots, e.g. Motors.Star-delta")),
            optional("before", Kind::Str, tr_const!("The entry to put it before; without before and after: at the end")),
            optional("after", Kind::Str, tr_const!("The entry to put it after")),
            optional("reset", Kind::Bool, tr_const!("Sort the entries of the category by name again instead")),
        ],
        needs_project: false,
        run: move_macro_tree_entry,
    },
    Tool {
        name: "delete_macro",
        help: tr_const!("Removes a macro, or one of its further variants, from a macro library file"),
        params: &[
            param("macros", Kind::Str, tr_const!("Macro library file (JSON, exported by the editor)")),
            param("name", Kind::Str, tr_const!("Macro name")),
            optional("variant", Kind::Str, tr_const!("Only this further variant (default: the whole macro)")),
        ],
        needs_project: false,
        run: delete_macro,
    },
    Tool {
        name: "insert_library_macro",
        help: tr_const!("Inserts a macro of a macro library file: on a page as a macro box, or as a new page after it if it holds a whole page"),
        params: &[
            param("macros", Kind::Str, tr_const!("Macro library file (JSON, exported by the editor)")),
            optional("page", Kind::Str, tr_const!("Page name as shown by list_pages (a mounting layout takes the panel layout of the macro)")),
            optional("segment", Kind::Str, tr_const!("Pre-planning segment path that takes the planned devices of the macro instead of a page, e.g. Plant/Area 1")),
            optional("name", Kind::Str, tr_const!("Macro of the library (default: its only macro)")),
            optional("variant", Kind::Str, tr_const!("Variant of the macro (default: its first)")),
            optional("values", Kind::Object, tr_const!("Values of the macro's parameters and placeholders by name")),
            optional("preset", Kind::Str, tr_const!("Value set of the macro; values given too come first")),
            optional("x", Kind::Num, tr_const!("X position in mm (not for a whole page)")),
            optional("y", Kind::Num, tr_const!("Y position in mm, downwards (not for a whole page)")),
        ],
        needs_project: true,
        run: insert_library_macro,
    },
    Tool {
        name: "import_preplanning",
        help: tr_const!("Imports pre-planning segments and planned devices from CSV or Excel (columns Segment, Tag, Kind, Description, Power (kW), Voltage, Part, Macro)"),
        params: &[param("path", Kind::Str, tr_const!("CSV or Excel file"))],
        needs_project: true,
        run: import_preplanning,
    },
    Tool {
        name: "import_monitored_parts",
        help: tr_const!("Imports the list of monitored parts from CSV or Excel (columns Part, Allowed, Section, Description); its entries are added to the list"),
        params: &[param("path", Kind::Str, tr_const!("CSV or Excel file")), optional("replace", Kind::Bool, tr_const!("The entries take the place of the list instead"))],
        needs_project: true,
        run: import_monitored_parts,
    },
    Tool {
        name: "generate_preplanning_pages",
        help: tr_const!("Generates a schematic page per planned device that has a macro and is not in the schematic yet"),
        params: &[
            param("macros", Kind::Str, tr_const!("Macro library file (JSON, exported by the editor)")),
            optional("segment", Kind::Str, tr_const!("Segment path (default: all segments)")),
        ],
        needs_project: true,
        run: generate_preplanning_pages,
    },
];

fn export_settings(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    super::write_output(path, openecraft_core::settings_scheme::export(s.project()?))?;
    Ok(json!({ "path": path }))
}

fn set_setting_level(s: &mut Session, a: &Args) -> Result<Value, String> {
    let level = openecraft_core::settings::SettingLevel::parse(a.req("level"))?;
    // The name a person signs with is theirs to set.
    let person = s.origin == openecraft_core::engine::Origin::Cli && s.plugins.ask_sign_off.is_some();
    if openecraft_core::signoff::persons_setting(a.req("key")) && !person {
        return Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, tr("The name of the person of this computer, who signs with it, is set by that person: in the settings of the editor or at a terminal").to_string()));
    }
    let path = openecraft_client::places::set_setting_level(level, a.req("key"), a.req("value"))?;
    s.follow_undo_steps();
    s.follow_author();
    Ok(json!({ "level": level.key(), "path": path.display().to_string() }))
}

fn import_settings(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let text = std::fs::read_to_string(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let left_out = openecraft_core::settings_scheme::left_out(s.project()?, &text);
    let taken = edit_copy(s, "import_settings", |prj| openecraft_core::settings_scheme::apply(prj, &text))?;
    let mut answer = json!({ "taken": taken });
    if let Some(why) = left_out {
        answer["left_out"] = json!(why);
    }
    Ok(answer)
}

fn import_plot_styles(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let table = openecraft_core::plotstyle::parse(&bytes)?;
    let styles = table.styles.len();
    let color_dependent = table.color_dependent;
    s.project()?.refuse_shadowed("plot_style_table", openecraft_core::model::standards::ONE)?;
    edit_copy(s, "import_plot_styles", |prj| {
        prj.plot_table = Some(table);
        Ok(())
    })?;
    Ok(json!({ "styles": styles, "color_dependent": color_dependent }))
}

fn export_check_scheme(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    super::write_output(path, openecraft_core::checks::scheme_json(s.project()?))?;
    Ok(json!({ "path": path }))
}

fn import_check_scheme(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let text = std::fs::read_to_string(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let name = a.str("name").map(str::trim).filter(|n| !n.is_empty()).map(str::to_string);
    edit_copy(s, "import_check_scheme", |prj| {
        match &name {
            Some(name) => openecraft_core::checks::import_scheme(prj, name, &text)?,
            None => openecraft_core::checks::apply_scheme(prj, &text)?,
        }
        let cs = prj.checks();
        Ok(json!({ "scheme": cs.scheme.map(|x| x.name.as_str()).unwrap_or_default(), "scheme_id": cs.settings.scheme_id, "disabled": cs.disabled_checks(), "levels": cs.message_levels().len() }))
    })
}

fn update_macro_boxes(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("macros");
    let lib = read_library(path)?;
    let name = a.str("name").map(str::trim).filter(|n| !n.is_empty());
    // One a standard of the project has needs no macro in the file.
    let prj = s.project()?;
    if let Some(name) = name.filter(|n| macros::find(prj, &lib, n).is_none()) {
        return Err(tr_fmt!("No macro named {}", name));
    }
    let scheme = match a.str("scheme").map(str::trim).filter(|s| !s.is_empty()) {
        Some(scheme) => Some(openecraft_core::macro_boxes::schemes::scheme(prj, scheme)?.clone()),
        None => None,
    };
    let choice = openecraft_core::macro_boxes::Choice { name, scheme: scheme.as_ref() };
    let (r, left) = edit_copy(s, "update_macro_boxes", |prj| {
        let limits = openecraft_core::collab::held::read_only(prj);
        let (kept, left) = openecraft_core::collab::kept_boxes(prj, &lib, choice, &[&limits]);
        Ok((openecraft_core::macro_boxes::update_except(prj, &lib, choice, &kept), left))
    })?;
    let mut told = json!({ "updated": r.updated, "locked": r.locked, "macros_not_found": r.missing, "refused": r.refused, "pages": r.pages, "kept_by_working_sections": r.held, "data_replaced": r.data_replaced });
    if let Some((_, why)) = left {
        told["kept_because"] = why.into();
    }
    Ok(told)
}

fn read_library(path: &str) -> Result<MacroLibrary, String> {
    let text = std::fs::read_to_string(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    MacroLibrary::from_json(&text).map_err(|e| tr_fmt!("Not a macro file: {}", e))
}

fn write_library(path: &str, lib: &MacroLibrary) -> Result<(), String> {
    let json = serde_json::to_string_pretty(lib).unwrap_or_default();
    super::write_output(path, json)
}

fn save_macro(s: &mut Session, a: &Args) -> Result<Value, String> {
    let m = openecraft_api::builtin::drawing::captured_macro(s.project()?, a, a.req("name").trim())?;
    into_library(a, m)
}

/// `import_dxf` and `import_dwg` put a drawing on a page; this puts it into the library.
fn macro_from_drawing(_: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let scale = openecraft_api::builtin::common::num_in(a, "scale", 0.0001, 10_000.0)?.unwrap_or(1.0);
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let drawing = DrawingClip::read(&Project::default(), &openecraft_dwg::dwg::drawing_dxf(&bytes)?)?;
    let (size, skipped) = (drawing.size * scale, drawing.skipped.clone());
    let mut m = drawing.into_macro(scale, path.rsplit(['/', '\\']).next().unwrap_or(path))?;
    if let Some(name) = a.str("name") {
        m.name = name.trim().to_string();
    }
    let layers: Vec<String> = m.clip.layers.iter().map(|l| l.name.clone()).collect();
    let mut saved = into_library(a, m)?;
    saved["layers"] = json!(layers);
    saved["width"] = json!(size.x);
    saved["height"] = json!(size.y);
    saved["not_imported"] = json!(skipped);
    Ok(saved)
}

/// Saves `m` in the library file with the variant, the handle and the data the parameters give.
fn into_library(a: &Args, mut m: Macro) -> Result<Value, String> {
    let path = a.req("macros");
    let mut lib = if std::path::Path::new(path).exists() { read_library(path)? } else { MacroLibrary::default() };
    let name = m.name.clone();
    let name = name.as_str();
    if name.is_empty() {
        return Err(tr("The macro needs a name").into());
    }
    m.category = a.str("category").unwrap_or_default().trim().to_string();
    if let Some(d) = a.str("description") {
        m.description = d.to_string();
    }
    openecraft_api::builtin::drawing::given_handle(a, &mut m)?;
    if let Some(old) = lib.get(name).filter(|old| old.is_page() != m.is_page()) {
        return Err(if old.is_page() { tr_fmt!("Macro {} holds a whole page", name) } else { tr_fmt!("Macro {} holds items of a page", name) });
    }
    let variant = a.str("variant").unwrap_or_default().trim().to_string();
    let (kind, placeholders) = (m.kind_key(), m.placeholders());
    let existed = lib.get(name).is_some();
    let replaced = lib.upsert_variant(m, &variant);
    // They are of the macro, not of the variant: what is not given stays.
    for (key, field) in lib.macros.iter_mut().filter(|m| m.name == name).flat_map(|m| m.data.fields_mut()) {
        if let Some(given) = a.str(key) {
            *field = given.trim().to_string();
        }
    }
    write_library(path, &lib)?;
    let variant = if variant.is_empty() { FIRST_VARIANT.to_string() } else { variant };
    Ok(json!({ "macro": name, "variant": variant, "kind": kind, "new_macro": !existed, "replaced": replaced, "placeholders": placeholders }))
}

fn list_macros(_: &mut Session, a: &Args) -> Result<Value, String> {
    let lib = read_library(a.req("macros"))?;
    let list: Vec<Value> = lib
        .macros
        .iter()
        .map(|m| {
            json!({
                "name": m.name,
                "category": m.category,
                "number": openecraft_core::item_numbers::number_of_macro(m).map(|n| n.to_string()),
                "description": m.description,
                "version": m.data.version,
                "source_project": m.data.source_project,
                "reference": m.data.reference,
                "kind": m.kind_key(),
                "pages": m.is_page().then(|| m.pages.len() + 1),
                "variants": m.variant_names(),
                "representations": m.representation_keys(),
                "placeholders": m.placeholders(),
                "parameters": m.parameters,
                "value_sets": m.value_sets.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(),
                "symbols": m.clip.symbols.len() + m.pages.iter().map(|p| p.clip.symbols.len()).sum::<usize>(),
                "wires": m.clip.wires.len() + m.pages.iter().map(|p| p.clip.wires.len()).sum::<usize>(),
            })
        })
        .collect();
    Ok(json!({ "macros": list }))
}

fn set_macro_number(_: &mut Session, a: &Args) -> Result<Value, String> {
    let (path, name) = (a.req("macros"), a.req("name"));
    let mut lib = read_library(path)?;
    openecraft_core::item_numbers::set_macro_number(&mut lib.macros, name, a.req("number"))?;
    write_library(path, &lib)?;
    let number = lib.get(name).and_then(openecraft_core::item_numbers::number_of_macro).map(|n| n.to_string());
    Ok(json!({ "macro": name, "number": number }))
}

fn move_macro_tree_entry(_: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("macros");
    let mut lib = read_library(path)?;
    let to = openecraft_api::builtin::numbering::tree_place(a)?;
    let order = openecraft_core::item_numbers::move_macro_in_tree(&lib.macros.iter().collect::<Vec<_>>(), &mut lib.order, a.req("entry").trim(), to)?;
    write_library(path, &lib)?;
    Ok(json!({ "order": order }))
}

fn delete_macro(_: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("macros");
    let mut lib = read_library(path)?;
    let name = a.req("name");
    lib.remove(name, a.str("variant").unwrap_or_default())?;
    write_library(path, &lib)?;
    Ok(json!({ "deleted": name, "variant": a.str("variant").map(str::trim).filter(|v| !v.is_empty()), "macros": lib.macros.len() }))
}

/// The macro by the library file: the command `insert_macro` takes its content.
fn insert_library_macro(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("macros");
    let text = std::fs::read_to_string(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let mut args = a.0.clone();
    args.remove("macros");
    args.insert("macro".into(), json!(text));
    edit_copy(s, "insert_library_macro", |prj| openecraft_api::builtin::drawing::insert_macro(prj, &Args(&args)))
}

fn import_preplanning(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let rows = if bytes.starts_with(b"PK") {
        openecraft_core::xlsx::read(&bytes)?.into_iter().next().map(|(_, rows)| rows).unwrap_or_default()
    } else {
        openecraft_core::xlsx::rows_of_csv(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}'))
    };
    let (segments, added, updated) = edit_copy(s, "import_preplanning", |prj| preplanning::import_rows(prj, &rows))?;
    Ok(json!({ "segments_created": segments, "devices_added": added, "devices_updated": updated }))
}

fn import_monitored_parts(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("path");
    let bytes = std::fs::read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)))?;
    let entries = openecraft_analysis::monitored::read(&bytes)?;
    let (read, replace) = (entries.len(), a.flag("replace"));
    edit_copy(s, "import_monitored_parts", |prj| {
        if replace {
            prj.monitored_parts.clear();
        }
        prj.monitored_parts.extend(entries);
        Ok(json!({ "read": read, "entries": prj.monitored_parts.len() }))
    })
}

fn generate_preplanning_pages(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("macros");
    let lib = read_library(path)?;
    edit_copy(s, "generate_preplanning_pages", |prj| {
        let roots: Vec<u64> = match a.str("segment") {
            Some(p) => {
                let want = p.trim().trim_matches('/');
                vec![prj.preplanning.segments.iter().map(|x| x.id).find(|id| preplanning::path(prj, *id) == want).ok_or_else(|| tr_fmt!("No segment {}", p))?]
            }
            None => prj.preplanning.segments.iter().filter(|x| x.parent == 0).map(|x| x.id).collect(),
        };
        let (mut pages, mut missing) = (Vec::new(), Vec::new());
        for r in roots {
            let (p, m) = preplanning::generate(prj, r, &lib);
            pages.extend(p);
            missing.extend(m.into_iter().filter(|x| !missing.contains(x)).collect::<Vec<_>>());
        }
        Ok(json!({ "pages": pages, "macros_not_found": missing }))
    })
}

fn generate_pages(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = a.req("macros");
    let lib = read_library(path)?;
    let g = edit_copy(s, "generate_pages", |prj| config::generate(prj, &lib))?;
    Ok(json!({ "removed": g.removed, "kept": g.kept, "pages": g.pages }))
}

#[cfg(test)]
mod tests;
