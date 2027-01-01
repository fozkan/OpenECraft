use super::*;

#[test]
fn registry_lists_all_names() {
    let mut r = Registry::default();
    r.command("a", "A", vec![], |_, _| Ok(Value::Null)).report("b", "B", |_, _| Ok(Table::default())).exporter("c", "C", "txt", |_| Ok(String::new()));
    assert_eq!(r.names().collect::<Vec<_>>(), [("command", "a"), ("report", "b"), ("exporter", "c")]);
}

#[test]
fn reports_are_found_by_title_name_and_keywords() {
    let mut r = Registry::default();
    r.report("inspection", "Inspection and test report", |_, _| Ok(Table::default())).keywords(["DIN VDE 0100-600", "IEC 60364-6"]);
    let report = &r.reports[0];
    let found = |q: &str| report.matches("Prüfbericht", q);
    // The title as shown (translated), the name and the keywords; case, spaces and
    // punctuation do not matter.
    for q in ["", "  ", "prüf", "INSPECTION", "VDE 0100 600", "vde0100-600", "0100-600", "DIN VDE", "60364-6", "iec 60364"] {
        assert!(found(q), "{q:?} finds the report");
    }
    // Every word in one of the texts.
    for q in ["VDE 0100 410", "60364 VDE", "test report", "-"] {
        assert_eq!(found(q), q == "-", "{q:?}");
    }
    r.report("other", "Other", |_, _| Ok(Table::default()));
    assert!(r.reports[1].keywords.is_empty() && !r.reports[1].matches("Other", "VDE"));
}

#[test]
fn commands_change_the_project_unless_they_say_otherwise() {
    let mut r = Registry::default();
    r.command("set_a", "A", vec![], |_, _| Ok(Value::Null)).command("show_a", "A", vec![], |_, _| Ok(Value::Null)).effect(Effect::Read);
    assert_eq!((r.commands[0].effect, r.commands[1].effect), (Effect::Change, Effect::Read));
    // An empty registry has no command to say it of.
    assert!(Registry::default().effect(Effect::Add).commands.is_empty());
    assert_eq!(serde_json::to_value([Effect::Read, Effect::Add, Effect::Change]).unwrap(), serde_json::json!(["read", "add", "change"]));
}

#[test]
fn titles_are_the_names_as_words() {
    for (name, expected) in [("list_pages", "List pages"), ("set_plc_card", "Set PLC card"), ("import_dxf", "Import DXF"), ("check", "Check"), ("pv_strings", "PV strings"), ("", "")] {
        assert_eq!(title(name), expected);
    }
}

#[test]
fn a_translator_answers_by_line_and_a_wrong_count_is_an_error() {
    let mut r = Registry::default();
    r.translator("upper", "Upper", "Capitals", |lines, _, target| Ok(lines.iter().map(|l| (l != "skip").then(|| format!("{target}:{}", l.to_uppercase()))).collect()));
    r.translator("short", "Short", "", |_, _, _| Ok(vec![Some("x".into())]));
    assert_eq!(r.names().collect::<Vec<_>>(), [("translator", "upper"), ("translator", "short")]);
    let lines = ["Motor".to_string(), "skip".to_string()];
    let got = r.translators[0].translate(&lines, "en", "de").unwrap();
    assert_eq!(got, BTreeMap::from([("Motor".to_string(), "de:MOTOR".to_string())]));
    assert!(r.translators[1].translate(&lines, "en", "de").unwrap_err().contains("short"));
}

#[test]
fn an_importer_gets_the_manufacturers_it_declares_and_the_user_is_not_asked_for_them() {
    let list = |name: &'static str, kind| {
        let mut r = Registry::default();
        let params = vec![crate::params::optional("fit", Kind::Bool, ""), crate::params::optional(name, kind, "")];
        r.importer_with("x", "X", &["x"], params, |_, a| {
            let mut project = Project::default();
            project.info.name = a.value(MANUFACTURERS).map(Value::to_string).unwrap_or_default();
            Ok(Imported { project, left_out: Vec::new() })
        });
        r.importers.remove(0)
    };
    let mut makers = Manufacturers::default();
    makers.set(None, "ACME", "Acme Controls").unwrap();
    let declares = list(MANUFACTURERS, Kind::Object);
    assert_eq!(declares.asked().iter().map(|p| p.name.as_ref()).collect::<Vec<_>>(), ["fit"]);
    assert_eq!(declares.import(b"", Map::new(), &makers).unwrap().project.info.name, r#"{"ACME":"Acme Controls"}"#);
    // An own parameter of that name, as a text, is the user's.
    for own in [list(MANUFACTURERS, Kind::Str), list("other", Kind::Object)] {
        assert_eq!(own.asked().len(), 2);
        assert_eq!(own.import(b"", Map::new(), &makers).unwrap().project.info.name, "");
    }
}
