use super::*;
use openecraft_core::model::parts_import_scheme::{self, FeatureRule, GroupRule};

/// A catalog of an invented supplier with an invented classification system.
const CATALOG: &str = r#"<BMECAT version="2005">
  <HEADER><SUPPLIER><SUPPLIER_NAME>Sample Parts Ltd</SUPPLIER_NAME></SUPPLIER></HEADER>
  <T_NEW_CATALOG>
    <CLASSIFICATION_SYSTEM>
      <CLASSIFICATION_SYSTEM_NAME>TEST-1.0</CLASSIFICATION_SYSTEM_NAME>
      <CLASSIFICATION_GROUPS>
        <CLASSIFICATION_GROUP><CLASSIFICATION_GROUP_ID>12</CLASSIFICATION_GROUP_ID><CLASSIFICATION_GROUP_NAME>Gadgets</CLASSIFICATION_GROUP_NAME></CLASSIFICATION_GROUP>
        <CLASSIFICATION_GROUP><CLASSIFICATION_GROUP_ID>1201</CLASSIFICATION_GROUP_ID><CLASSIFICATION_GROUP_NAME>Blinkers</CLASSIFICATION_GROUP_NAME><CLASSIFICATION_GROUP_PARENT_ID>12</CLASSIFICATION_GROUP_PARENT_ID></CLASSIFICATION_GROUP>
      </CLASSIFICATION_GROUPS>
    </CLASSIFICATION_SYSTEM>
    <PRODUCT>
      <SUPPLIER_PID>100</SUPPLIER_PID>
      <PRODUCT_DETAILS><DESCRIPTION_SHORT>Blinker</DESCRIPTION_SHORT></PRODUCT_DETAILS>
      <PRODUCT_FEATURES><FEATURE><FNAME>T001</FNAME><FVALUE>24</FVALUE><FUNIT>VLT</FUNIT></FEATURE></PRODUCT_FEATURES>
    </PRODUCT>
  </T_NEW_CATALOG>
</BMECAT>"#;

fn app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    (app, ctx)
}

fn import(app: &mut App, ctx: &egui::Context, text: &str) {
    app.import_parts(ctx, "sample.xml", text.as_bytes());
    finish(app, ctx);
}

fn finish(app: &mut App, ctx: &egui::Context) {
    while !app.jobs.is_empty() {
        app.poll_jobs(ctx);
        std::thread::yield_now();
    }
}

fn add_scheme(app: &mut App) {
    step(&mut app.session, "set_parts_import_scheme", |prj| {
        parts_import_scheme::set(
            prj,
            PartsImportScheme {
                name: "Sample".into(),
                suppliers: vec!["Sample*".into()],
                prefix: "SMP".into(),
                features: vec![FeatureRule { feature: "T001".into(), property: "part.voltage".into(), ..Default::default() }],
                groups: vec![GroupRule { class: "12".into(), group: "Signals".into(), ..Default::default() }],
                ..Default::default()
            },
        )
    })
    .unwrap();
}

#[test]
fn a_catalog_is_read_with_its_scheme_and_its_parts_get_a_class_of_its_tree() {
    let (mut app, ctx) = app();
    add_scheme(&mut app);
    import(&mut app, &ctx, CATALOG);
    let part = app.parts_db.get("SMP.100").unwrap().clone();
    assert_eq!((part.voltage.as_str(), part.group.as_str()), ("24 V", ""));
    assert_eq!(app.parts_import.as_ref().unwrap().catalog.as_ref().unwrap().scheme, "Sample");
    let tree = app.class_tree.clone().unwrap();
    assert_eq!((tree.system.as_str(), tree.len()), ("TEST-1.0", 2));
    // The project has the part too: both get the class and its product group.
    step(&mut app.session, "save_project_part", |prj| {
        prj.parts.push(part);
        Ok(())
    })
    .unwrap();
    app.part_classes = Some(Box::new(ClassDialog::new(vec!["SMP.100".into()], true, true)));
    ctx.run_ui(egui::RawInput::default(), |ui| app.part_classes_window(ui.ctx())).drop_without_applying_deltas();
    let (dialog, class) = (app.part_classes.take().unwrap(), tree.class(tree.find("1201").unwrap()).unwrap());
    app.assign_class(&ctx, &dialog, &class);
    let project = app.session.prj.parts.iter().find(|p| p.number == "SMP.100").unwrap();
    for part in [app.parts_db.get("SMP.100").unwrap(), project] {
        assert_eq!((part.class.name.as_str(), part.group.as_str()), ("Blinkers", "Signals"));
    }
    // The next catalog of the supplier: the same scheme, also for the copy in the project.
    import(&mut app, &ctx, &CATALOG.replace(">24<", ">230<"));
    let part = app.parts_db.get("SMP.100").unwrap();
    assert_eq!((part.voltage.as_str(), part.class.name.as_str(), part.group.as_str()), ("230 V", "Blinkers", "Signals"));
    assert_eq!(app.session.prj.parts.iter().find(|p| p.number == "SMP.100").unwrap().voltage, "230 V");
}

#[test]
fn the_dialog_goes_with_the_project_whose_parts_it_is_for() {
    let (mut app, ctx) = app();
    app.choose_class(vec!["A.1".into()], false, true);
    assert_eq!(app.part_classes.as_ref().unwrap().of, Some(app.current));
    app.replace_project(Project::new_default(), None);
    assert!(app.part_classes.is_none(), "its project is gone");
    app.choose_class(vec!["A.1".into()], true, false);
    app.replace_project(Project::new_default(), None);
    assert!(app.part_classes.is_some(), "the parts database stays");
    // That of a project closed in the meantime.
    app.part_classes.as_mut().unwrap().of = Some(app.current + 1);
    ctx.run_ui(egui::RawInput::default(), |ui| app.part_classes_window(ui.ctx())).drop_without_applying_deltas();
    assert!(app.part_classes.is_none());
}

#[test]
fn a_file_of_classes_is_opened_and_a_broken_one_is_told() {
    let (mut app, ctx) = app();
    app.part_classes = Some(Box::new(ClassDialog::new(vec!["A.1".into(), "A.2".into()], true, false)));
    app.read_classes(&ctx, b"code;name;parent\n1;A;1\n".to_vec());
    finish(&mut app, &ctx);
    assert!(app.class_tree.is_none());
    assert_eq!(app.messages.last().unwrap().level, crate::style::Level::Error);
    app.read_classes(&ctx, b"code;name;level\n1;Gadgets;1\n11;Blinkers;2\n".to_vec());
    finish(&mut app, &ctx);
    assert_eq!(app.class_tree.as_ref().unwrap().len(), 2);
    for find in ["", "blink", "rocket"] {
        app.part_classes.as_mut().unwrap().find = find.into();
        ctx.run_ui(egui::RawInput::default(), |ui| app.part_classes_window(ui.ctx())).drop_without_applying_deltas();
        assert!(app.part_classes.is_some());
    }
}
