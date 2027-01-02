use super::super::testkit::{click, frame};
use super::*;
use openecraft_core::sample::demo_project;

fn kit() -> (Session, Plugins, SchemesUi, egui::Context) {
    (Session::new(demo_project(), None), Plugins::new(Vec::<String>::new()), SchemesUi::default(), egui::Context::default())
}

/// The form of a kind is drawn from its fields, a change is one undo step and the scheme of a file is applied like one typed.
#[test]
fn a_scheme_is_chosen_changed_applied_and_deleted_in_the_one_editor() {
    let (mut session, plugins, mut st, ctx) = kit();
    let draw = |st: &mut SchemesUi, session: &mut Session, click_on: Option<&str>| match click_on {
        Some(text) => click(&ctx, text, egui::Modifiers::NONE, &mut |ui| schemes_pane(session, &plugins, st, ui)),
        None => frame(&ctx, Vec::new(), &mut |ui| schemes_pane(session, &plugins, st, ui)).0,
    };
    draw(&mut st, &mut session, None);
    draw(&mut st, &mut session, Some("standard"));
    let draft = st.draft.as_mut().expect("the shipped scheme is shown");
    assert_eq!(draft.scheme["kinds"].as_array().unwrap().len(), 5);
    draft.scheme["settings"] = json!(false);
    let (rev, before) = (session.history.rev, openecraft_core::model::Project::clone(&session.prj));
    st.apply(&mut session, &plugins);
    assert!(matches!(st.said, Some(Ok(_))));
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert!(!session.prj.comparison_schemes[0].settings);
    let file = KINDS[0].to_file(&st.draft.as_ref().unwrap().scheme);
    draw(&mut st, &mut session, Some("Delete"));
    assert!(session.prj.comparison_schemes.is_empty() && st.draft.is_none(), "the shipped one again");
    session.undo();
    session.undo();
    assert_eq!(openecraft_core::model::Project::clone(&session.prj), before);
    st.import(&file).unwrap();
    assert!(st.draft.as_ref().is_some_and(|d| d.of.is_none()));
    st.apply(&mut session, &plugins);
    assert!(!session.prj.comparison_schemes[0].settings);
}

/// The form shows the scheme as the project has it, and no other scheme is written over by a name.
#[test]
fn the_form_follows_an_undo_and_a_taken_name_is_refused() {
    let (mut session, plugins, mut st, ctx) = kit();
    let add = |st: &mut SchemesUi, session: &mut Session, name: &str| {
        let mut scheme = KINDS[0].new_scheme();
        scheme["name"] = json!(name);
        st.draft = Some(Draft { chosen: Value::Null, scheme, of: None });
        st.apply(session, &plugins);
    };
    add(&mut st, &mut session, "A");
    st.draft.as_mut().unwrap().scheme["settings"] = json!(true);
    st.apply(&mut session, &plugins);
    session.undo();
    frame(&ctx, Vec::new(), &mut |ui| schemes_pane(&mut session, &plugins, &mut st, ui));
    let draft = st.draft.as_ref().unwrap();
    assert_eq!((draft.of.as_deref(), &draft.scheme["settings"]), (Some("A"), &json!(false)));
    let rev = session.history.rev;
    add(&mut st, &mut session, "A");
    assert!(matches!(st.said, Some(Err(_))) && session.history.rev == rev);
    // Under another name it is a scheme of its own.
    add(&mut st, &mut session, "B");
    assert_eq!(session.prj.comparison_schemes.len(), 2);
}

/// Every kind draws its form, also with a row in each list, and a frame alone changes nothing.
#[test]
fn every_kind_draws_and_drawing_changes_nothing() {
    let (mut session, plugins, mut st, ctx) = kit();
    let rev = session.history.rev;
    for (i, kind) in KINDS.iter().enumerate() {
        let mut scheme = kind.new_scheme();
        for f in kind.fields {
            match f.edit {
                Edit::List(inner) => scheme[f.key] = json!([scheme_kinds::object(inner)]),
                Edit::Optional(inner) => scheme[f.key] = scheme_kinds::object(inner),
                _ => {}
            }
        }
        st.kind = i;
        st.draft = Some(Draft { chosen: Value::Null, scheme: scheme.clone(), of: None });
        let texts = frame(&ctx, Vec::new(), &mut |ui| schemes_pane(&mut session, &plugins, &mut st, ui)).1;
        assert!(kind.fields.iter().all(|f| texts.iter().any(|(t, _)| t == f.title)), "{}: {texts:?}", kind.kind);
        assert_eq!(st.draft.as_ref().unwrap().scheme, scheme, "{}", kind.kind);
    }
    assert_eq!(session.history.rev, rev);
    st.kind = 2;
    st.draft = Some(Draft { chosen: Value::Null, scheme: KINDS[2].new_scheme(), of: None });
    st.apply(&mut session, &plugins);
    assert!(matches!(st.said, Some(Err(_))), "a scheme without a name is not put in");
}

/// A bundle is drawn with the schemes it names, and *Use schemes* lets the project use them all in one undo step.
#[test]
fn a_bundle_shows_its_schemes_and_is_used_in_one_step() {
    let (_, plugins, mut st, ctx) = kit();
    let mut prj = demo_project();
    prj.comparison_schemes.push(openecraft_core::model::comparison::ComparisonScheme { name: "By tag".into(), ..Default::default() });
    prj.revision_marking.styles.push(openecraft_core::model::revision_style::RevisionStyle { name: "Red".into(), ..Default::default() });
    let mut session = Session::new(prj, None);
    st.kind = KINDS.iter().position(|k| k.kind == "workflow_bundle").unwrap();
    let mut scheme = KINDS[st.kind].new_scheme();
    scheme["name"] = json!("Supplier");
    scheme["schemes"]["comparison_scheme"] = json!(session.prj.scheme_named("comparison_scheme", "By tag"));
    scheme["schemes"]["revision_style"] = json!(session.prj.scheme_named("revision_style", "Red"));
    scheme["schemes"]["check_scheme"] = json!(Named { id: "gone".into(), name: "Gone".into() });
    st.draft = Some(Draft { chosen: Value::Null, scheme, of: None });
    let texts = frame(&ctx, Vec::new(), &mut |ui| schemes_pane(&mut session, &plugins, &mut st, ui)).1;
    for shown in ["By tag", "Red", "Gone (missing)", "(unchanged)"] {
        assert!(texts.iter().any(|(t, _)| t == shown), "{shown}: {texts:?}");
    }
    st.draft.as_mut().unwrap().scheme["schemes"]["check_scheme"] = Value::Null;
    st.apply(&mut session, &plugins);
    assert!(matches!(st.said, Some(Ok(_))), "{:?}", st.said);
    let (rev, before) = (session.history.rev, openecraft_core::model::Project::clone(&session.prj));
    click(&ctx, "Use schemes", egui::Modifiers::NONE, &mut |ui| schemes_pane(&mut session, &plugins, &mut st, ui));
    assert!(matches!(st.said, Some(Ok(_))), "{:?}", st.said);
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!((session.prj.scheme_in_use("comparison_scheme").as_deref(), session.prj.scheme_in_use("revision_style").as_deref()), (Some("By tag"), Some("Red")));
    session.undo();
    assert_eq!(openecraft_core::model::Project::clone(&session.prj), before);
}

/// Another pane opens a scheme here, or a new one of its kind.
#[test]
fn another_pane_shows_a_scheme_or_a_new_one() {
    let (mut session, plugins, mut st, ctx) = kit();
    run_named(&mut session, &plugins, "set_macro_update_scheme", json!({ "name": "Drives", "macros": ["Drive*"] })).unwrap();
    st.show(&session.prj, "macro_update_scheme", "Drives");
    let texts = frame(&ctx, Vec::new(), &mut |ui| schemes_pane(&mut session, &plugins, &mut st, ui)).1;
    assert!(texts.iter().any(|(t, _)| t == "Update schemes of macros"), "{texts:?}");
    let draft = st.draft.as_ref().unwrap();
    assert_eq!((draft.of.as_deref(), &draft.scheme["macros"]), (Some("Drives"), &json!(["Drive*"])));
    st.show(&session.prj, "macro_update_scheme", "");
    assert!(st.draft.as_ref().is_some_and(|d| d.of.is_none()));
}
