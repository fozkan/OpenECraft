use super::*;
use openecraft_core::analysis::Analysis;
use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use serde_json::{json, Map, Value};

fn args(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

#[test]
fn every_built_in_export_runs_on_the_demo_project() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let mut names = std::collections::HashSet::new();
    for e in builtin() {
        assert!(names.insert(e.name.clone()), "duplicate export {}", e.name);
        assert!(!e.extension.is_empty() && !e.title.is_empty());
        let mut a = if e.params.iter().any(|p| p.name == "page") { args(json!({ "page": "1" })) } else { Map::new() };
        if e.params.iter().any(|p| p.name == "harness") {
            a.insert("harness".into(), json!("-WH1"));
        }
        openecraft_core::params::check(&e.params, &a).unwrap();
        let out = (e.run)(&prj, &an, &Args(&a)).unwrap_or_else(|err| panic!("{}: {err}", e.name));
        match out.content {
            Export::Binary(b) => assert!(e.binary && !b.is_empty(), "{}", e.name),
            Export::Text(t) => assert!(!e.binary && !t.is_empty(), "{}", e.name),
        }
    }
    assert!(names.contains("svg") && names.contains("jt") && names.len() >= 17);
}

#[test]
fn exports_check_their_parameters() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let svg = builtin().into_iter().find(|e| e.name == "svg").unwrap();
    assert!((svg.run)(&prj, &an, &Args(&Map::new())).is_err(), "svg needs a page");
    assert!((svg.run)(&prj, &an, &Args(&args(json!({ "page": "99" })))).unwrap_err().contains("99"));
    let step = builtin().into_iter().find(|e| e.name == "step").unwrap();
    let out = (step.run)(&prj, &an, &Args(&args(json!({ "file": "cabinet.stp" })))).unwrap().text().unwrap();
    assert!(out.contains("FILE_NAME('cabinet.stp'"));
    let mut empty = Project::default();
    empty.layout.enclosures.clear();
    let gltf = builtin().into_iter().find(|e| e.name == "gltf").unwrap();
    assert!((gltf.run)(&empty, &Analysis::build(&empty), &Args(&Map::new())).is_err(), "no layout");
}

#[test]
fn exports_say_what_they_lack_and_name_their_language() {
    let mut prj = openecraft_core::sample::example("lamp_circuit").unwrap();
    prj.harnesses.clear();
    let an = Analysis::build(&prj);
    let all = builtin();
    let run = |name: &str| (all.iter().find(|e| e.name == name).unwrap().run)(&prj, &an, &Args(&serde_json::Map::new()));
    for name in ["kbl", "kbl_zip", "harness_json", "harness_processing", "wire_komax", "wire_schleuniger", "wire_rittal", "harness_gltf", "harness_jt"] {
        assert_eq!(run(name).err().as_deref(), Some("The project has no harnesses"), "{name}");
    }
    let html = run("html").unwrap().text().unwrap();
    assert!(html.starts_with("<!DOCTYPE html><html lang=\"en\">"), "{}", &html[..60]);
    // The wire list opens in spreadsheets with its units intact.
    assert!(run("wire_list").unwrap().text().unwrap().starts_with('\u{feff}'));
}

#[test]
fn the_pinouts_of_one_or_all_plugs_are_exported() {
    let prj = openecraft_core::sample::example("connector_handling").unwrap();
    let an = Analysis::build(&prj);
    let all = builtin();
    let e = all.iter().find(|e| e.name == "pinouts").unwrap();
    let run = |args: serde_json::Value| (e.run)(&prj, &an, &Args(args.as_object().unwrap()));
    let every = run(serde_json::json!({})).unwrap().text().unwrap();
    assert!(every.contains("-X11") && every.contains("-X21"));
    let one = run(serde_json::json!({ "plug": "-X15" })).unwrap().text().unwrap();
    assert!(one.contains("dsub 9") && !one.contains("-X11"));
    assert_eq!(run(serde_json::json!({ "plug": "-X99" })).err().as_deref(), Some("No plug -X99"));
}

#[test]
fn the_whole_list_keeps_the_order_of_file_export() {
    let names: Vec<String> = builtin().into_iter().map(|e| e.name).collect();
    let at = |n: &str| names.iter().position(|x| x == n).unwrap_or_else(|| panic!("{n}"));
    assert_eq!(names.len(), openecraft_core::exporters::builtin().len() + PLACES.len());
    assert_eq!(&names[..14], ["svg", "png", "jpg", "bmp", "gif", "tiff", "png_zip", "svg_zip", "html", "pdf", "dxf", "dxf_zip", "dwg", "dwg_zip"]);
    assert_eq!(at("harness_jt"), at("harness_gltf") + 1);
    assert_eq!(at("lighting_report_pdf"), at("lighting_report") + 1);
    assert_eq!((at("lighting_stf"), at("lighting_ifc")), (at("lighting_report") + 2, at("lighting_report") + 3));
    assert_eq!(at("harness_solidcraft"), at("harness_jt") + 1);
    assert_eq!(&names[at("marking_xlsx") + 1..at("marking_xlsx") + 7], ["gltf", "step", "iges", "ifc", "jt", "parasolid"]);
    assert_eq!(&names[at("parasolid") + 1..at("parasolid") + 3], ["solidcraft", "kicad_netlist"]);
}

/// The page with -K1 of the demo project.
fn k1_page(prj: &Project) -> usize {
    prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap()
}

#[test]
fn the_exports_write_sheets_on_request() {
    let demo = demo_project();
    let an = openecraft_analysis::builtin_analysis(&demo);
    let export = |name: &str, sheets: bool| {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        let args = serde_json::json!({ "sheets": sheets });
        (e.run)(&demo, &an, &openecraft_core::params::Args(args.as_object().unwrap())).unwrap().content
    };
    let (openecraft_core::ext::Export::Text(sheets), openecraft_core::ext::Export::Text(side_by_side)) = (export("dxf", true), export("dxf", false)) else { panic!() };
    assert!(sheets.contains("AC1018") && side_by_side.contains("AC1018"));
    assert!(matches!(export("dwg", true), openecraft_core::ext::Export::Binary(b) if b.starts_with(b"AC1018")));
}

#[test]
fn the_exports_explode_symbols_on_request() {
    let demo = demo_project();
    let an = openecraft_analysis::builtin_analysis(&demo);
    let page = demo.pages[k1_page(&demo)].name.clone();
    let dxf = |options: serde_json::Value| {
        let e = builtin().into_iter().find(|e| e.name == "dxf").unwrap();
        let mut args = options.as_object().unwrap().clone();
        args.insert("page".into(), page.clone().into());
        let openecraft_core::ext::Export::Text(t) = (e.run)(&demo, &an, &openecraft_core::params::Args(&args)).unwrap().content else { panic!() };
        t
    };
    for sheets in [false, true] {
        assert!(dxf(serde_json::json!({ "sheets": sheets })).contains("\nINSERT\n"));
        assert!(!dxf(serde_json::json!({ "sheets": sheets, "explode": true })).contains("\nINSERT\n"));
    }
}

/// A project with two rooms that have a ceiling light each; +R1 is an office.
fn lit_rooms() -> Project {
    let mut prj = Project::default();
    prj.info.name = "Lit rooms".into();
    for (name, x) in [("+R1", 0.0), ("+R2", 6000.0)] {
        let mut room = openecraft_core::panel::new_room(&mut prj, name, 4000.0, 3000.0, 2800.0);
        room.site = Some(openecraft_core::model::panel::SitePlace { x, z: 0.0, angle: 0.0 });
        prj.layout.enclosures.push(room);
        let ri = prj.layout.enclosures.len() - 1;
        let q = openecraft_core::panel::site_poses(&prj)[ri].apply([2000.0, 0.0, 1500.0]);
        openecraft_core::installation::place(&mut prj, ri, "GEN.LAMP-CEILING-LED", [q[0], q[2]]).unwrap();
    }
    prj.layout.enclosures[0].lighting.usage = "office".into();
    prj
}

#[test]
fn the_lighting_report_is_a_pdf_with_a_page_per_room() {
    let prj = lit_rooms();
    let an = Analysis::build(&prj);
    let e = builtin().into_iter().find(|e| e.name == "lighting_report_pdf").unwrap();
    let pdf = |a: Value| openecraft_i18n::with_lang(openecraft_i18n::Lang::En, || (e.run)(&prj, &an, &Args(&args(a))).map(|x| String::from_utf8_lossy(&x.content.into_bytes()).into_owned()));
    let all = pdf(json!({})).unwrap();
    assert!(all.starts_with("%PDF-1.4"));
    assert_eq!(all.matches("/Type /Page ").count(), 2);
    assert!(all.contains("/MediaBox [0 0 595.28 841.89]") && all.contains("/Title (Lit rooms)"));
    assert!(all.contains("/Title (Lighting of +R1)") && all.contains("/Title (Lighting of +R2)"));
    let one = openecraft_pdf::pdf::decoded::contents(&pdf(json!({ "room": "+R1" })).unwrap());
    assert_eq!(one.matches("/Type /Page ").count(), 1);
    assert!(one.contains("(Average illuminance) Tj") && one.contains("(GEN.LAMP-CEILING-LED) Tj"));
    assert!(pdf(json!({ "room": "+R9" })).unwrap_err().contains("+R9"));
    // A project without lighting: one page that says so.
    let bare = Project::default();
    let none = (e.run)(&bare, &Analysis::build(&bare), &Args(&Map::new())).unwrap();
    assert_eq!(String::from_utf8_lossy(&none.content.into_bytes()).matches("/Type /Page ").count(), 1);
}

#[test]
fn rooms_and_luminaires_are_handed_over_as_ifc() {
    let prj = (openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "office_lighting").unwrap().build)();
    let an = Analysis::build(&prj);
    let e = builtin().into_iter().find(|e| e.name == "lighting_ifc").unwrap();
    assert_eq!(e.extension, "ifc");
    let run = |a: serde_json::Value| String::from_utf8((e.run)(&prj, &an, &Args(a.as_object().unwrap())).unwrap().content.into_bytes()).unwrap();
    let ifc = run(serde_json::json!({}));
    assert!(ifc.contains("FILE_NAME('rooms.ifc',") && ifc.contains("FILE_SCHEMA(('IFC2X3'));"));
    assert_eq!([ifc.matches("=IFCSPACE(").count(), ifc.matches("=IFCFLOWTERMINAL(").count(), ifc.matches("=IFCLIGHTFIXTURETYPE(").count()], [3, 20, 2]);
    assert!(run(serde_json::json!({ "file": "office.ifc" })).contains("FILE_NAME('office.ifc',"));
}

#[test]
fn the_wire_machine_exports_write_names_and_markings_in_the_characters_of_a_profile() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let c = an.connections.iter().find(|c| c.harness == "-WH1").unwrap();
    openecraft_core::model::connection::set_number(&mut prj, &c.wires, "Ölpumpe 1", true);
    let an = Analysis::build(&prj);
    for name in ["wire_komax", "wire_schleuniger", "wire_rittal"] {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        let accepts = e.accepts.clone().unwrap_or_else(|| panic!("{name} declares no characters"));
        assert!(!accepts.accepts_name("Ölpumpe 1"), "{name}");
        let plain = (e.run)(&prj, &an, &Args(&Map::new())).unwrap();
        assert!(plain.changed.is_empty() && plain.clone().text().unwrap().contains("Ölpumpe 1"), "{name}: without a profile as in the project");
        let a = args(json!({ openecraft_core::interchange::CHARSET: accepts }));
        let out = (e.run)(&prj, &an, &Args(&a)).unwrap();
        assert_eq!(out.changed, [openecraft_core::charset::Changed { from: "Ölpumpe 1".into(), to: "Oelpumpe 1".into() }], "{name}");
        let text = out.text().unwrap();
        assert!(text.contains("Oelpumpe 1") && !text.contains("Ölpumpe"), "{name}: {text}");
    }
}

#[test]
fn pages_are_exported_as_pictures() {
    let prj = demo_project();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let run = |name: &str, a: Value| {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        let a = args(a);
        openecraft_core::params::check(&e.params, &a)?;
        (e.run)(&prj, &an, &Args(&a)).map(|x| match x.content {
            Export::Binary(b) => b,
            Export::Text(_) => panic!("{name} is no text"),
        })
    };
    // Width and height stand behind the signature and the head of the first chunk.
    let width = |png: &[u8]| u32::from_be_bytes(png[16..20].try_into().unwrap());
    let one = run("png", json!({ "page": "1", "width": 640 })).unwrap();
    assert!(one.starts_with(b"\x89PNG") && width(&one) == 640);
    assert!(run("png", json!({})).is_err(), "png needs a page");
    assert!(run("png", json!({ "page": "1", "width": 5 })).is_err());
    let files = openecraft_core::zip::read_zip(&run("png_zip", json!({ "pages": "1-2", "width": 640 })).unwrap()).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].1, one);
    for (kind, start) in [("png", &b"\x89PNG"[..]), ("jpg", b"\xff\xd8\xff"), ("bmp", b"BM"), ("gif", b"GIF89a"), ("tiff", b"II")] {
        let one = run(kind, json!({ "page": "1", "width": 640, "depth": 8 })).unwrap();
        assert!(one.starts_with(start), "{kind}");
        let files = openecraft_core::zip::read_zip(&run("png_zip", json!({ "pages": "1", "type": kind, "width": 640, "depth": 8 })).unwrap()).unwrap();
        assert!(files.len() == 1 && files[0].0.ends_with(&format!(".{kind}")) && files[0].1 == one, "{kind}");
    }
    assert!(run("png_zip", json!({ "type": "webp" })).is_err());
    let small = run("jpg", json!({ "page": "1", "width": 640, "quality": 20 })).unwrap();
    assert!(small.len() < run("jpg", json!({ "page": "1", "width": 640 })).unwrap().len());
}

#[test]
fn chosen_pages_are_exported_as_a_drawing_each() {
    let mut prj = demo_project();
    prj.structures.page_tree = vec!["=".into(), "+".into()];
    for (i, page) in prj.pages.iter_mut().enumerate() {
        page.designation.clear();
        (page.function, page.location, page.name) = ("A1".into(), format!("CAB{}", i % 2), (i + 1).to_string());
    }
    let an = openecraft_analysis::builtin_analysis(&prj);
    let run = |name: &str, a: Value| {
        let e = builtin().into_iter().find(|e| e.name == name).unwrap();
        let a = args(a);
        openecraft_core::params::check(&e.params, &a).unwrap();
        (e.run)(&prj, &an, &Args(&a)).unwrap().content.into_bytes()
    };
    // What a program sees of a drawing: its import as a page.
    let shapes = |drawing: &[u8]| {
        let mut read = Project::default();
        openecraft_core::ops::add_page(&mut read, openecraft_core::model::PageKind::Schematic, 0);
        let imported = openecraft_dwg::dwg::import_drawing(&mut read, drawing, "", 0, Default::default()).unwrap();
        imported.shapes + imported.texts
    };
    for (kind, folders, explode) in [("dxf", true, false), ("dwg", true, true), ("dxf", false, true), ("dwg", false, false)] {
        let files = openecraft_core::zip::read_zip(&run(&format!("{kind}_zip"), json!({ "pages": "1-3", "folders": folders, "explode": explode }))).unwrap();
        let expected = if folders { ["=A1/+CAB0/1", "=A1/+CAB1/2", "=A1/+CAB0/3"] } else { ["=A1+CAB0_1", "=A1+CAB1_2", "=A1+CAB0_3"] };
        assert_eq!(files.iter().map(|f| f.0.clone()).collect::<Vec<_>>(), expected.map(|n| format!("{n}.{kind}")));
        for (i, (name, drawing)) in files.iter().enumerate() {
            assert!(*drawing == run(kind, json!({ "page": (i + 1).to_string(), "explode": explode })), "{name} is not the export of its page");
            assert!(shapes(drawing) > 20, "{name}");
        }
    }
}

#[test]
fn pages_are_exported_and_imported_as_visio() {
    let prj = demo_project();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let exp = builtin().into_iter().find(|e| e.name == "vsdx").unwrap();
    let run = |a: Value| {
        let a = args(a);
        openecraft_core::params::check(&exp.params, &a).unwrap();
        match (exp.run)(&prj, &an, &Args(&a)).unwrap().content {
            Export::Binary(b) => b,
            Export::Text(_) => panic!("vsdx is binary"),
        }
    };
    let grouped = run(json!({ "pages": "1-2" }));
    let flat = run(json!({ "pages": "1-2", "explode": true }));
    let page2_of = |zip_bytes: &[u8]| {
        let files = openecraft_core::zip::read_zip(zip_bytes).unwrap();
        String::from_utf8(files.into_iter().find(|(n, _)| n == "visio/pages/page2.xml").unwrap().1).unwrap()
    };
    assert!(page2_of(&grouped).contains("Type=\"Group\""));
    assert!(!page2_of(&flat).contains("Type=\"Group\""));

    let imp = crate::importers::builtin().into_iter().find(|i| i.name == "visio").unwrap();
    assert!(imp.reads("plan.vsdx") && imp.reads("old.VDX") && !imp.reads("plan.dxf"));
    let imported = (imp.run)(&grouped, &Args(&args(json!({ "fit": true })))).unwrap();
    assert_eq!(imported.project.pages.len(), 2);
    assert!(!imported.project.pages[1].graphics().shapes().is_empty());
}

#[test]
fn a_pdf_is_scaled_to_a_paper_format_on_request() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let e = builtin().into_iter().find(|e| e.name == "pdf").unwrap();
    let run = |a: Value| {
        let a = args(a);
        openecraft_core::params::check(&e.params, &a)?;
        (e.run)(&prj, &an, &Args(&a)).map(|x| x.text().unwrap())
    };
    let boxes = |pdf: &str, size: &str| pdf.matches(&format!("/MediaBox [0 0 {size}]")).count();
    assert_eq!(boxes(&run(json!({ "paper": "A4" })).unwrap(), "841.89 595.28"), prj.pages.len());
    assert_eq!(boxes(&run(json!({ "paper": "A4", "margin": 0 })).unwrap(), "841.89 595.28"), prj.pages.len());
    assert_eq!(boxes(&run(json!({})).unwrap(), "1190.55 841.89"), prj.pages.len());
    assert_eq!(run(json!({ "margin": 5 })).unwrap_err(), "The margin needs a paper format");
    assert_eq!(run(json!({ "paper": "A4", "margin": 100 })).unwrap_err(), "A margin of 100 mm leaves no room on A4");
    assert!(run(json!({ "paper": "Custom" })).is_err());
    // Every format the parameter offers is one.
    for paper in e.params.iter().find(|p| p.name == "paper").unwrap().values.as_ref().unwrap().list() {
        assert!(run(json!({ "paper": paper, "pages": "1" })).is_ok(), "{paper}");
    }
}
