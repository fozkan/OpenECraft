use super::*;
use crate::builtin::step_testing::{refused, setup, step};
use crate::output::{export_content, find as tool, NoFiles};
use crate::Plugins;
use openecraft_core::zip::read_zip;

fn define(p: &Plugins, prj: &Project, args: Value) -> Project {
    step(p, prj, "define_working_section", args, true, &[])
}

fn listed(p: &Plugins, prj: &Project) -> Value {
    p.run_read(p.command("list_working_sections").unwrap(), prj, &Default::default()).unwrap()
}

fn report(p: &Plugins, prj: &Project, args: Value) -> Result<Value, String> {
    (tool("report").unwrap().run)(p, Some(&mut prj.clone()), &Args(args.as_object().unwrap()), &mut NoFiles)
}

/// The demo project with a section of the device -K1, one of the first page and one of all cables.
fn with_sections() -> (Plugins, Project) {
    let (p, prj) = setup();
    let prj = define(&p, &prj, json!({ "name": "contactor", "title": "Contactor", "objects": "device", "filter": "device.tag = \"-K1\"" }));
    let prj = define(&p, &prj, json!({ "name": "first_page", "filter": format!("page.name = \"{}\"", prj.pages[0].name) }));
    let prj = define(&p, &prj, json!({ "name": "wiring", "objects": "cable" }));
    (p, prj)
}

#[test]
fn a_section_is_created_changed_listed_and_deleted_as_steps() {
    let (p, prj) = with_sections();
    let all = listed(&p, &prj);
    assert_eq!((&all[0]["title"], &all[0]["objects"], &all[0]["count"]), (&json!("Contactor"), &json!("device"), &json!(1)));
    assert_eq!((&all[1]["title"], &all[1]["pages"]), (&json!("first_page"), &json!([prj.pages[0].name])));
    assert_eq!(all[2]["count"], json!(prj.cables.len()));
    assert_eq!(all[0]["overlaps"], json!([]));

    // Only what is given changes.
    let wider = define(&p, &prj, json!({ "name": "contactor", "filter": "" }));
    let all = listed(&p, &wider);
    assert_eq!((&all[0]["title"], &all[0]["objects"]), (&json!("Contactor"), &json!("device")));
    let shared = all[0]["overlaps"].as_array().unwrap().iter().find(|o| o["name"] == "first_page").map(|o| o["count"].clone());
    let back = all[1]["overlaps"].as_array().unwrap().iter().find(|o| o["name"] == "contactor").map(|o| o["count"].clone());
    assert_eq!(shared, back, "{all}");

    let gone = step(&p, &wider, "delete_working_section", json!({ "name": "contactor" }), true, &[]);
    assert_eq!(listed(&p, &gone).as_array().unwrap().len(), 2);
}

#[test]
fn views_and_sections_keep_to_their_own_commands() {
    let (p, prj) = with_sections();
    let view = |name: &str, section: bool| json!({ "definition": json!({ "name": name, "root": "device", "working_section": section }).to_string() });
    let message = "contactor is a working section: define_working_section changes it";
    assert_eq!(refused(&p, &prj, "define_view", view("contactor", false)), message);
    assert!(refused(&p, &prj, "define_view", view("other", true)).starts_with("other is a working section"));
    assert_eq!(refused(&p, &prj, "delete_view", json!({ "name": "contactor" })), "No view definition named contactor");
    let prj = step(&p, &prj, "define_view", view("mine", false), true, &[]);
    assert_eq!(refused(&p, &prj, "define_working_section", json!({ "name": "mine" })), "mine is the name of a view");
    assert_eq!(refused(&p, &prj, "define_working_section", json!({ "name": "pages" })), "pages is the name of a view");
    assert_eq!(refused(&p, &prj, "define_working_section", json!({ "name": "My part" })), "The name of a working section must be snake_case: My part");
    assert!(refused(&p, &prj, "define_working_section", json!({ "name": "a", "filter": "page.name =" })).contains("The formula ends too early"));
    let e = refused(&p, &prj, "delete_working_section", json!({ "name": "mine" }));
    assert_eq!((e.as_str(), crate::kind_of(&e)), ("No working section named mine", crate::ErrorKind::NotFound));

    // A section is listed and run as a view: the same objects.
    let views = (tool("list_views").unwrap().run)(&p, Some(&mut prj.clone()), &Args(&Default::default()), &mut NoFiles).unwrap();
    assert!(views.as_array().unwrap().iter().any(|v| v["name"] == "contactor" && v["working_section"] == true));
    let run = json!({ "view": "contactor" });
    let ran = (tool("run_view").unwrap().run)(&p, Some(&mut prj.clone()), &Args(run.as_object().unwrap()), &mut NoFiles).unwrap();
    assert_eq!(ran["total"], json!(1));
}

#[test]
fn page_exports_hold_the_pages_of_the_section() {
    let (p, prj) = with_sections();
    let export = |args: Value| export_content(&p, None, &prj, &Args(args.as_object().unwrap()), None);
    let files = |args: Value| read_zip(&export(args).unwrap().into_bytes()).unwrap().len();
    let drawn = prj.pages.iter().filter(|pg| pg.symbols.iter().any(|s| s.tag == "-K1")).count();
    for format in ["svg_zip", "dxf_zip"] {
        assert_eq!(files(json!({ "format": format })), prj.pages.len(), "{format}");
        assert_eq!(files(json!({ "format": format, "working_section": "contactor" })), drawn, "{format}");
        assert_eq!(files(json!({ "format": format, "options": "working_section=first_page" })), 1, "{format}");
    }
    let pdf_pages = |args: Value| export(args).unwrap().text().unwrap().matches("/Type /Page ").count();
    assert_eq!(pdf_pages(json!({ "format": "pdf" })), prj.pages.len());
    assert_eq!(pdf_pages(json!({ "format": "pdf", "working_section": "contactor" })), drawn);
    let dxf = |args: Value| export(args).unwrap().text().unwrap();
    let first = dxf(json!({ "format": "dxf", "page": prj.pages[0].name }));
    assert_eq!(dxf(json!({ "format": "dxf", "working_section": "first_page" })), first);

    let refused = |args: Value| export(args).err().unwrap();
    assert_eq!(refused(json!({ "format": "pdf", "working_section": "first_page", "options": format!("pages={}", prj.pages[1].name) })), "None of the pages to export is in the working section");
    assert_eq!(refused(json!({ "format": "pdf", "working_section": "nope" })), "No working section named nope");
    assert_eq!(refused(json!({ "format": "wire_list", "working_section": "contactor" })), "The export wire_list cannot be limited to a working section");
}

#[test]
fn the_filter_reads_the_project_before_it_is_translated() {
    let (p, mut prj) = setup();
    prj.languages.source = "en".into();
    prj.languages.targets = vec!["de".into()];
    prj.pages[1].description = "Drive".into();
    prj.languages.dictionary.entry("Drive".into()).or_default().insert("de".into(), "Antrieb".into());
    let prj = define(&p, &prj, json!({ "name": "drives", "filter": "page.description = \"Drive\"" }));
    let args = json!({ "format": "svg_zip", "language": "de", "working_section": "drives" });
    let out = export_content(&p, None, &prj, &Args(args.as_object().unwrap()), None).unwrap();
    let files = read_zip(&out.into_bytes()).unwrap();
    assert_eq!(files.len(), 1);
    assert!(String::from_utf8_lossy(&files[0].1).contains("Antrieb"));
}

#[test]
fn reports_hold_the_rows_of_the_section() {
    let (p, prj) = with_sections();
    let rows = |kind: &str, section: &str| report(&p, &prj, json!({ "kind": kind, "working_section": section })).map(|r| r["rows"].as_array().unwrap().clone());
    let all = report(&p, &prj, json!({ "kind": "device_list" })).unwrap()["rows"].as_array().unwrap().clone();
    let own: Vec<Value> = all.iter().filter(|r| r[0] == "-K1").cloned().collect();
    assert!(!own.is_empty() && own.len() < all.len());
    assert_eq!(rows("device_list", "contactor").unwrap(), own);
    assert_eq!(rows("table_of_contents", "first_page").unwrap().len(), 1);

    // The quantities are those of the section, not of the project.
    let bom = rows("bill_of_materials", "contactor").unwrap();
    let (sum, lines) = bom.split_last().unwrap();
    // No line of the marking, the wiring or the panel; a component of an assembly is below its line.
    assert!(!lines.is_empty() && lines.iter().all(|r| r[7] == "-K1" || r[0].as_str().unwrap().contains('.')), "{bom:?}");
    assert_eq!(sum[6], "Sum");
    let whole = report(&p, &prj, json!({ "kind": "cable_totals" })).unwrap()["rows"].clone();
    assert_eq!(json!(rows("cable_totals", "wiring").unwrap()), whole);
    assert_eq!(rows("cable_totals", "contactor").unwrap(), Vec::<Value>::new());

    // Its rows are pages, which no section of devices can tell apart.
    assert!(rows("table_of_contents", "contactor").unwrap_err().contains("contactor"));
    assert_eq!(rows("device_list", "nope").unwrap_err(), "No working section named nope");
}

#[test]
fn the_cable_reports_hold_the_cables_of_the_section() {
    let (p, mut prj) = with_sections();
    let cable = prj.cables[0].tag.clone();
    // A second one that is not drawn: its rows lead nowhere.
    prj.cables.push(openecraft_core::model::Cable { tag: "-W99".into(), ..prj.cables[0].clone() });
    let prj = define(&p, &prj, json!({ "name": "one_cable", "objects": "cable", "filter": format!("cable.tag = \"{cable}\"") }));
    for kind in ["cable_overview", "cable_diagram", "cable_connections", "cable_sizing"] {
        let rows = |section: Option<&str>| report(&p, &prj, json!({ "kind": kind, "working_section": section })).map(|r| r["rows"].as_array().unwrap().clone());
        let all = rows(None).unwrap();
        assert_eq!(rows(Some("wiring")).unwrap(), all, "{kind}");
        let own: Vec<Value> = all.iter().filter(|r| r[0] == cable.as_str()).cloned().collect();
        // The sizing leaves out a cable without a connection.
        assert!(!own.is_empty() && (own.len() < all.len() || kind == "cable_sizing"), "{kind}");
        assert_eq!(rows(Some("one_cable")).unwrap(), own, "{kind}");
        assert!(rows(Some("contactor")).unwrap_err().contains("contactor"), "{kind}");
    }
}

#[test]
fn the_connection_list_holds_the_connections_with_either_end_in_the_section() {
    let (p, prj) = with_sections();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let tag = |pin: openecraft_core::netlist::PinRef| prj.pages[pin.page].symbols[pin.sym].tag.clone();
    // A device that connections only lead to.
    let target = an.connections.iter().map(|c| tag(c.b)).find(|t| !t.is_empty() && an.connections.iter().all(|c| tag(c.a) != *t)).unwrap();
    let prj = define(&p, &prj, json!({ "name": "target", "objects": "device", "filter": format!("device.tag = \"{target}\"") }));
    let count = |section: &str| report(&p, &prj, json!({ "kind": "connection_list", "working_section": section })).unwrap()["rows"].as_array().unwrap().len();
    assert_eq!(count("target"), an.connections.iter().filter(|c| tag(c.b) == target).count());
    assert_eq!(count("wiring"), an.connections.iter().filter(|c| !c.cable.is_empty()).count());
    // A page holds the connections that come from another one too.
    let page = an.connections.iter().find(|c| c.a.page != c.b.page).map(|c| c.b.page).unwrap();
    let prj = define(&p, &prj, json!({ "name": "target_page", "filter": format!("page.name = \"{}\"", prj.pages[page].name) }));
    let rows = report(&p, &prj, json!({ "kind": "connection_list", "working_section": "target_page" })).unwrap()["rows"].as_array().unwrap().len();
    assert_eq!(rows, an.connections.iter().filter(|c| c.a.page == page || c.b.page == page).count());
}

#[test]
fn a_report_that_gathers_objects_in_a_row_is_refused() {
    let (p, prj) = with_sections();
    let def = json!({ "name": "by_place", "root": "device", "groups": ["device.location"], "columns": [{ "header": "Count", "aggregate": "count" }] });
    let prj = step(&p, &prj, "define_report", json!({ "definition": def.to_string() }), false, &[]);
    let nets = json!({ "name": "my_nets", "root": "net", "columns": [{ "header": "Net", "format": "net.name" }] });
    let prj = step(&p, &prj, "define_report", json!({ "definition": nets.to_string() }), false, &[]);
    assert!(report(&p, &prj, json!({ "kind": "by_place", "working_section": "contactor" })).unwrap_err().contains("contactor"));
    // They lead to one place of the net or the identifier, which is on more pages.
    for kind in ["my_nets", "potential_list", "structure_overview"] {
        assert!(report(&p, &prj, json!({ "kind": kind, "working_section": "first_page" })).unwrap_err().contains("first_page"), "{kind}");
    }
}

#[test]
fn the_context_commands_of_the_area_are_typed() {
    for c in CTX_COMMANDS {
        assert!(crate::builtin::TYPED.contains(&c.name), "{}", c.name);
    }
}

#[test]
fn a_held_section_is_listed_with_its_branch_and_released_as_a_step() {
    let (p, mut prj) = with_sections();
    let e = refused(&p, &prj, "release_working_section", json!({ "name": "contactor" }));
    assert_eq!((e.as_str(), crate::kind_of(&e)), ("The open project holds no working section named contactor for a branch; on a branch, switch back to the project first", crate::ErrorKind::NotFound));
    let limit = held::take(&prj, "sub", "contactor").unwrap();
    held::hold(&mut prj.subprojects, limit);
    assert_eq!(listed(&p, &prj)[0]["held_by"], "sub");
    assert!(refused(&p, &prj, "rename_device", json!({ "tag": "-K1", "new_tag": "-K99" })).contains("contactor (sub)"));
    let free = step(&p, &prj, "release_working_section", json!({ "name": "contactor" }), true, &[]);
    assert_eq!(listed(&p, &free)[0]["held_by"], Value::Null);
}
