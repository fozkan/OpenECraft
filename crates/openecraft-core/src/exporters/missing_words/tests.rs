use super::*;
use crate::model::{Page, PageKind, SymbolInst};
use serde_json::{json, Map, Value};

/// Two pages with texts, German and French as targets.
fn project() -> Project {
    let mut prj = Project { pages: Default::default(), ..Project::default() };
    prj.languages.targets = vec!["de".into(), "fr".into()];
    for (id, tag, text) in [(1, "-M1", "Motor; main\nCrusher 1"), (2, "-M2", "=1+1 \"spare\"\nCrusher 2"), (3, "-M3", "Valve")] {
        let mut pg = Page::new(id, &id.to_string(), "", PageKind::Schematic);
        pg.symbols.push(SymbolInst { id: id + 10, tag: tag.into(), function_text: text.into(), ..Default::default() });
        prj.pages.push(pg);
    }
    prj
}

fn args(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn list(prj: &Project, a: Value) -> Vec<Vec<String>> {
    rows(prj, &Args(&args(a))).unwrap()
}

/// The rows with `t` as the German and French translation of each text that has none.
fn filled(mut rows: Vec<Vec<String>>, t: impl Fn(&str, &str) -> String) -> Vec<Vec<String>> {
    let header = rows[0].clone();
    for r in rows.iter_mut().skip(1) {
        for i in 2..r.len() {
            r[i] = t(&header[i], &r[0]);
        }
    }
    rows
}

fn all_of(p: &Proposal) -> Proposal {
    p.only(&p.rows.iter().map(|r| r.key.clone()).collect())
}

#[test]
fn the_list_of_two_pages_goes_out_per_language_and_comes_back_in_both_formats() {
    let prj = project();
    let german = list(&prj, json!({ "pages": "1-2", "target": "de" }));
    assert_eq!(german[0], ["en", "used_in", "de"]);
    assert_eq!(german[1..].iter().map(|r| (r[0].as_str(), r[1].as_str())).collect::<Vec<_>>(), [("=1+1 \"spare\"", "2 -M2"), ("Crusher %0", "1 -M1, 2 -M2"), ("Motor; main", "1 -M1")], "without the third page");
    assert_eq!(list(&prj, json!({ "pages": "1-2" }))[0], ["en", "used_in", "de", "fr"]);
    assert!(rows(&prj, &Args(&args(json!({ "target": "it" })))).unwrap_err().contains("it"));
    assert!(rows(&prj, &Args(&args(json!({ "pages": "9" })))).unwrap_err().contains('9'));
    // A translation may look like a formula too.
    let back = filled(german, |l, t| format!("-{l} {t}"));
    for bytes in [csv(&back).into_bytes(), workbook(back)] {
        let p = propose(&prj, &bytes).unwrap();
        assert_eq!((p.count(Action::Change), p.conflicts(), p.left_out.len()), (3, 0, 0));
        let mut after = prj.clone();
        apply(&mut after, &all_of(&p));
        let scope = scope(&after, &Args(&args(json!({ "pages": "1-2" })))).unwrap();
        assert!(translation::missing_words_in(&after, "de", scope.as_ref()).is_empty());
        assert_eq!(translation::missing_words_in(&after, "fr", scope.as_ref()).len(), 3);
        assert_eq!(after.languages.lookup("=1+1 \"spare\"", "de").as_deref(), Some("-de =1+1 \"spare\""));
        assert_eq!(after.languages.lookup("Crusher 2", "de").as_deref(), Some("-de Crusher 2"));
        assert_eq!(propose(&after, &bytes).unwrap().count(Action::Unchanged), 3, "a second import changes nothing");
    }
}

#[test]
fn no_cell_of_the_csv_is_a_formula_and_every_text_reads_back_as_it_is() {
    let cells = ["=1+1", "+24 V", "-X1", "@SUM(A1)", "'=A1", "''-x", "'quoted'", "plain", "a;b", "a\"b", "\tTab"];
    let text = csv(&cells.map(|c| vec!["x".to_string(), c.to_string()]));
    for (line, cell) in text.trim_start_matches('\u{feff}').lines().zip(cells) {
        let shown = line.strip_prefix("x;").unwrap().trim_matches('"');
        assert!(!shown.starts_with(['=', '+', '-', '@', '\t']), "{cell}: {line}");
    }
    let back = read(text.as_bytes()).unwrap();
    assert_eq!(back.into_iter().map(|r| r[1].clone()).collect::<Vec<_>>(), cells.map(|c| Cell::Text(c.into())));
}

#[test]
fn an_import_lists_changed_and_unknown_texts_and_leaves_out_wrong_cells() {
    let mut prj = project();
    let file = "en;used_in;de;fr;it;note\nMotor; main;;x;;;\n\"Motor; main\";;Motor;;Motore;n\nCrusher %0;;Brecher;Concasseur %1;;\nValve;;;;;\nPump;;Pumpe;;;\nValve;;Ventil;;;\n";
    prj.pages[2].symbols[0].function_text = "Valve\nOEC".into();
    prj.languages.add_keep("OEC");
    let p = propose(&prj, format!("{file}OEC;;Oec;;;\n").as_bytes()).unwrap();
    let row = |k: &str| p.rows.iter().find(|r| r.key == k).unwrap();
    assert_eq!(row("Motor; main").changes, [FieldChange { field: "de".into(), old: String::new(), new: "Motor".into(), conflict: false }]);
    assert_eq!(row("Crusher %0").action, Action::Unchanged, "one lost the number, the other names a placeholder that is none");
    assert_eq!(p.left_out.len(), 3, "both cells and the language that is no target: {:?}", p.left_out);
    assert_eq!(row("Valve").action, Action::Unchanged, "an empty cell changes nothing");
    assert_eq!(p.rows.iter().filter(|r| r.key == "Valve").nth(1).unwrap().action, Action::Ambiguous, "named twice");
    for k in ["Pump", "OEC", "Motor"] {
        assert_eq!((row(k).action, row(k).reason.is_empty()), (Action::Ambiguous, false), "{k}");
    }
    assert_eq!(p.ignored, ["note".to_string()].into());
    let mut after = prj.clone();
    apply(&mut after, &all_of(&p));
    assert_eq!(after.languages.dictionary.keys().collect::<Vec<_>>(), ["Motor; main"]);
    assert_eq!(after.languages.targets, prj.languages.targets);
}

#[test]
fn a_translation_of_a_person_stays_unless_overwritten_and_a_machine_made_one_is_replaced() {
    let mut prj = project();
    translation::set(&mut prj, "Valve", "de", "Ventil");
    translation::fill(&mut prj, "fr", &[("Valve".to_string(), "Clapet".to_string())].into());
    let mut p = propose(&prj, b"en;de;fr\nValve;Klappe;Vanne\n").unwrap();
    assert_eq!(p.conflicts(), 1);
    let mut after = prj.clone();
    apply(&mut after, &p);
    let of = |prj: &Project, l: &str| prj.languages.lookup("Valve", l).unwrap().into_owned();
    assert_eq!((of(&after, "de"), of(&after, "fr")), ("Ventil".into(), "Vanne".into()));
    assert!(!after.languages.is_machine("Valve", "fr"), "a person made it");
    p.overwrite_conflicts();
    apply(&mut after, &p);
    assert_eq!(of(&after, "de"), "Klappe");
}

#[test]
fn a_file_of_another_language_or_without_columns_is_refused_and_an_excel_csv_in_its_code_page_is_read() {
    let prj = project();
    assert!(propose(&prj, b"").is_err());
    assert!(propose(&prj, b"de;en\nVentil;Valve\n").unwrap_err().contains("de"));
    assert!(propose(&prj, b"tag;id\n-K1;1\n").unwrap_err().contains("tag"));
    assert!(propose(&prj, b"en;de;DE\nValve;a;b\n").unwrap_err().contains("de"));
    let p = propose(&prj, b"en;de\r\nValve;K\xFChlventil\r\n").unwrap();
    assert_eq!(p.rows[0].changes[0].new, "Kühlventil");
}

#[test]
fn a_formula_without_a_value_in_a_workbook_is_told_and_not_taken() {
    let prj = project();
    let text = |c: &str| Cell::Text(c.into());
    assert!(translated("Valve", Some(&Cell::Formula("=A2".into()))).unwrap_err().contains("=A2"));
    assert!(translated("Valve", Some(&Cell::Error("#NAME?".into()))).is_err());
    assert_eq!(translated("Valve", Some(&text(" Ventil\n links "))), Ok(Some("Ventil links".into())), "one line");
    assert_eq!(translated("Valve", None), Ok(None));
    // The other cells of the workbook are taken.
    let rows = [["en", "de"], ["Valve", "Ventil"]].map(|r| r.map(String::from).to_vec()).to_vec();
    assert_eq!(propose(&prj, &workbook(rows)).unwrap().count(Action::Change), 1);
}

#[test]
fn many_places_of_a_text_are_a_number_in_the_file() {
    let mut prj = Project { pages: Default::default(), ..Project::default() };
    prj.languages.targets = vec!["de".into()];
    for id in 1..=25 {
        prj.pages.push(Page::new(id, &id.to_string(), "Overview", PageKind::Schematic));
    }
    assert_eq!(list(&prj, json!({}))[1][1], "1, 2, 3, 4, 5, 6, 7, 8, 9, 10 (+15)");
    prj.info.description = "Overview".into();
    assert!(list(&prj, json!({}))[1][1].contains("(+16)"));
}
