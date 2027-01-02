use super::*;
use crate::reports::table;
use openecraft_core::block_format::evaluate_text;
use openecraft_core::forms::{ReportColumn, ReportSort};
use openecraft_core::model::{Page, PageKind, ReportKind};
use openecraft_core::netlist::{pin_designation, PinRef};
use openecraft_core::sample::{demo_project, EXAMPLES};
use openecraft_i18n::tr;
use std::collections::BTreeMap;

fn col(header: &'static str, format: &str, width: f32) -> ReportColumn {
    ReportColumn { header: header.into(), format: format.into(), width, ..ReportColumn::default() }
}

/// The table of contents as a definition.
fn table_of_contents() -> ReportDef {
    ReportDef {
        name: "table_of_contents".into(),
        root: ReportRoot::Page,
        columns: vec![
            col("Page", "page.name", 1.0),
            ReportColumn { optional: true, ..col("Document kind", "page.document", 1.0) },
            col("Description", "page.description", 4.0),
            col("Type", "page.type", 2.0),
            col("Devices", "page.symbols", 1.0),
        ],
        ..ReportDef::default()
    }
}

/// The equality harness of the plan (decision 5): a definition gives the table of the
/// report function, cell by cell, on the demo and on every example project, in English and
/// in German (headers as shown, so that one the catalog would translate is translated);
/// returns the number of rows they have in all.
fn assert_same(def: &ReportDef, kind: ReportKind) -> usize {
    assert_same_with(def, kind, |t| t)
}

/// [`assert_same`] against the table of the report function as `old` leaves it.
fn assert_same_with(def: &ReportDef, kind: ReportKind, old: impl Fn(Table) -> Table) -> usize {
    assert_same_by(def, kind, old, |_, a, b| a == b)
}

/// [`assert_same_with`], `same` telling whether the cells of a column are.
fn assert_same_by(def: &ReportDef, kind: ReportKind, old: impl Fn(Table) -> Table, same: impl Fn(usize, &str, &str) -> bool) -> usize {
    use openecraft_core::params::text;
    use openecraft_i18n::{with_lang, Lang};
    let projects: Vec<(&str, Project, Analysis)> = std::iter::once(("demo", demo_project())).chain(EXAMPLES.iter().map(|e| (e.key, (e.build)()))).map(|(n, p)| {
        let an = Analysis::build(&p);
        (n, p, an)
    }).collect();
    let mut rows = 0;
    for lang in [Lang::En, Lang::De] {
        with_lang(lang, || {
            for (name, prj, an) in &projects {
                let old = old(table(prj, an, kind));
                let new = run(prj, an, def).unwrap();
                let shown = |t: &Table| t.headers.iter().map(|h| text(h).to_string()).collect::<Vec<_>>();
                assert_eq!(shown(&new), shown(&old), "{name} {lang:?}: headers");
                assert_eq!(new.widths, old.widths, "{name}: widths");
                for (i, (a, b)) in new.rows.iter().zip(&old.rows).enumerate() {
                    assert!(a.len() == b.len() && a.iter().zip(b).enumerate().all(|(c, (a, b))| same(c, a, b)), "{name} {lang:?}: row {i}: {a:?} against {b:?}");
                }
                assert_eq!(new.rows.len(), old.rows.len(), "{name}: rows");
                rows += new.rows.len();
                assert_eq!(new.targets, old.targets, "{name}: targets");
                assert_eq!((&new.tag_columns, &new.device_link_columns, new.sum_rows), (&old.tag_columns, &old.device_link_columns, old.sum_rows), "{name}: tag and link columns, sum rows");
            }
        });
    }
    rows
}

#[test]
fn the_table_of_contents_runs_from_a_definition_equal_to_its_function() {
    assert!(assert_same(&table_of_contents(), ReportKind::TableOfContents) > 0);
}

#[test]
fn a_filter_and_sorts_choose_and_order_the_rows() {
    let prj = demo_project();
    let def = ReportDef {
        filter: "page.symbols > 0".into(),
        sorts: vec![ReportSort { format: "page.symbols".into(), descending: true }],
        columns: vec![col("Page", "page.name", 1.0), col("Devices", "page.symbols", 1.0)],
        ..ReportDef::default()
    };
    let t = run_alone(&prj, &def).unwrap();
    let counts: Vec<usize> = t.rows.iter().map(|r| r[1].parse().unwrap()).collect();
    assert!(!counts.is_empty() && counts.iter().all(|&n| n > 0));
    assert!(counts.windows(2).all(|w| w[0] >= w[1]), "{counts:?}");
    assert_eq!(counts.len(), prj.pages.iter().filter(|p| !p.symbols.is_empty()).count());
}

#[test]
fn a_format_that_does_not_parse_is_refused_and_an_empty_optional_column_left_out() {
    let prj = demo_project();
    let bad = ReportDef { columns: vec![col("Page", "page.name &", 1.0)], ..ReportDef::default() };
    assert!(run_alone(&prj, &bad).is_err());
    let def = ReportDef { columns: vec![col("Page", "page.name", 0.0), ReportColumn { optional: true, ..col("Nothing", "\"\"", 1.0) }], ..ReportDef::default() };
    let t = run_alone(&prj, &def).unwrap();
    assert_eq!(t.headers.len(), 1);
    assert_eq!(t.widths, vec![1.0]);
}

#[test]
fn group_formats_make_one_row_of_equal_objects_with_their_aggregates_and_a_total() {
    let prj = demo_project();
    let agg = |header: &'static str, format: &str, a: Aggregate| ReportColumn { aggregate: Some(a), ..col(header, format, 1.0) };
    let def = ReportDef {
        groups: vec!["page.type".into()],
        columns: vec![
            col("Type", "page.type", 1.0),
            agg("Pages", "page.name", Aggregate::Count),
            agg("Devices", "page.symbols", Aggregate::Sum),
            agg("Most", "page.symbols", Aggregate::Max),
            agg("Names", "page.name", Aggregate::List),
        ],
        total: true,
        ..ReportDef::default()
    };
    let t = run_alone(&prj, &def).unwrap();
    let mut types: Vec<String> = Vec::new();
    for p in &prj.pages {
        let ty = run_alone(&prj, &ReportDef { columns: vec![col("Type", "page.type", 1.0)], filter: format!("page.name = \"{}\"", p.name), ..ReportDef::default() }).unwrap().rows[0][0].clone();
        if !types.contains(&ty) {
            types.push(ty);
        }
    }
    assert_eq!(t.sum_rows, 1);
    assert_eq!(t.rows.len(), types.len() + 1, "a row per page type and the total");
    let (groups, total) = t.rows.split_at(types.len());
    assert_eq!(groups.iter().map(|r| r[0].clone()).collect::<Vec<_>>(), types, "in the order of their first page");
    let n = |r: &Vec<String>, i: usize| r[i].parse::<usize>().unwrap();
    assert_eq!(groups.iter().map(|r| n(r, 1)).sum::<usize>(), prj.pages.len());
    let symbols: usize = prj.pages.iter().map(|p| p.symbols.len()).sum();
    assert_eq!(groups.iter().map(|r| n(r, 2)).sum::<usize>(), symbols);
    assert!(groups.iter().all(|r| n(r, 3) <= n(r, 2)));
    assert!(groups.iter().all(|r| r[4].split(", ").count() <= n(r, 1)));
    assert_eq!(total[0], vec![String::new(), prj.pages.len().to_string(), symbols.to_string(), prj.pages.iter().map(|p| p.symbols.len()).max().unwrap().to_string(), all_names(&prj)]);
    assert_eq!(t.targets.first(), Some(&Some((0, 0))), "a group row jumps to its first page");
    assert_eq!(t.targets.last(), Some(&None));
}

/// The different page names, as a list column gives them.
fn all_names(prj: &Project) -> String {
    let mut names: Vec<&str> = Vec::new();
    for p in prj.pages.iter().map(|p| p.name.as_str()).filter(|n| !n.is_empty()) {
        if !names.contains(&p) {
            names.push(p);
        }
    }
    names.join(", ")
}

#[test]
fn quantities_add_up_in_the_unit_of_the_first_and_other_texts_are_errors() {
    let q = |x: f64, u: &str| Value::quantity(x, openecraft_core::format_lang::find_unit(u).unwrap());
    let a = combine(Aggregate::Sum, vec![q(2.0, "m"), q(50.0, "cm")]);
    assert_eq!(a.text(), "2.5 m");
    assert_eq!(combine(Aggregate::Avg, vec![Value::Num(1.0), Value::Num(2.0)]).text(), "1.5");
    assert_eq!(combine(Aggregate::Min, Vec::new()), Value::Empty);
    assert!(matches!(combine(Aggregate::Sum, vec![Value::Num(1.0), Value::Text("x".into())]), Value::Error(_)));
}

#[test]
fn the_built_in_analysis_has_the_definitions_of_the_project_but_none_named_as_a_built_in_report() {
    use openecraft_core::model::ReportId;
    let mut prj = demo_project();
    let def = |name: &str| ReportDef { name: name.into(), columns: vec![col("Page", "page.name", 1.0)], ..ReportDef::default() };
    prj.forms.report_defs = vec![def("page_names"), def("device_list")];
    let an = crate::builtin_analysis(&prj);
    let table = an.report(&prj, ReportId::new("page_names")).expect("the project's report");
    assert_eq!(table.rows.len(), prj.pages.len());
    assert_eq!(an.reports().iter().filter(|r| r.name == "device_list").count(), 1, "the built-in report stays the only one of its name");
    assert_ne!(an.report(&prj, ReportId::new("device_list")).unwrap().headers, table.headers);
}

#[test]
fn a_stored_definition_that_does_not_run_any_more_says_why() {
    use openecraft_core::model::ReportId;
    let mut prj = demo_project();
    prj.forms.report_defs = vec![ReportDef { name: "old".into(), columns: vec![col("Page", "user.gone", 1.0)], ..ReportDef::default() }];
    let an = crate::builtin_analysis(&prj);
    let table = an.report(&prj, ReportId::new("old")).unwrap();
    assert_eq!(table.header_keys(), ["Error"]);
    assert!(table.rows.len() == 1 && table.rows[0][0].contains("user.gone"), "{:?}", table.rows);
    assert!(table.failed, "report blocks keep their pages");
}

#[test]
fn a_definition_of_a_newer_version_is_kept_as_it_is_and_says_so() {
    let mut prj = demo_project();
    let count = ReportColumn { aggregate: Some(Aggregate::Count), ..col("Pages", "", 1.0) };
    let def = |name: &str| ReportDef { name: name.into(), columns: vec![count.clone()], ..ReportDef::default() };
    prj.forms.report_defs = vec![def("known"), def("root"), def("aggregate")];
    let mut file: serde_json::Value = serde_json::from_str(&prj.to_json()).unwrap();
    let defs = &mut file["forms"]["report_defs"];
    assert_eq!((defs[0]["root"].as_str(), defs[0]["columns"][0]["aggregate"].as_str()), (Some("page"), Some("count")));
    defs[1]["root"] = "galaxy".into();
    defs[2]["columns"][0]["aggregate"] = "median".into();
    let read = Project::from_json(&file.to_string()).expect("the rest of the project opens");
    let [known, root, aggregate] = &read.forms.report_defs[..] else { panic!("three definitions") };
    assert_eq!((&known.root, &known.columns[0].aggregate), (&ReportRoot::Page, &Some(Aggregate::Count)));
    assert!(run_alone(&read, known).is_ok());
    assert!(run_alone(&read, root).unwrap_err().contains("galaxy"));
    assert!(run_alone(&read, aggregate).unwrap_err().contains("median"));
    let saved: serde_json::Value = serde_json::from_str(&read.to_json()).unwrap();
    assert_eq!(saved["forms"]["report_defs"], file["forms"]["report_defs"], "saved as they were");
}

#[test]
fn the_table_of_a_code_step_fits_its_columns_or_is_refused() {
    use openecraft_core::ext::{ReportStep, ReportStepFn};
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let def = ReportDef { name: "pages".into(), columns: vec![col("Page", "page.name", 1.0)], code: "odd".into(), ..ReportDef::default() };
    let with = |step: Arc<ReportStepFn>| run_with(&prj, &an, &def, &ReportSteps::from([("odd".to_string(), ReportStep { name: "odd".into(), title: "Odd".into(), run: step, reads: None })]));
    let t = with(Arc::new(|prj: &Project, _: &Analysis, mut t: Table| {
        t.headers.push("More".into());
        t.targets = vec![Some((prj.pages.len(), 0)), Some((0, 0))];
        (t.sum_rows, t.not_summed, t.tag_columns) = (1000, vec![1, 2], vec![7]);
        Ok(t)
    }))
    .unwrap();
    assert!(t.rows.len() > 2 && t.rows.iter().all(|r| r.len() == 2));
    assert_eq!((t.widths.len(), t.targets.len(), t.sum_rows), (2, t.rows.len(), t.rows.len()));
    assert_eq!((t.targets[0], t.targets[1]), (None, Some((0, 0))), "a page the project does not have");
    assert_eq!((t.not_summed, t.tag_columns), (vec![1], Vec::new()));
    let error = with(Arc::new(|_: &Project, _: &Analysis, mut t: Table| {
        t.rows[0].push("lost".into());
        Ok(t)
    }))
    .unwrap_err();
    assert!(error.contains("odd"), "{error}");
}

#[test]
fn a_form_adds_up_the_sums_of_a_definition_but_no_mean_or_extreme() {
    let agg = |header: &'static str, a: Aggregate| ReportColumn { aggregate: Some(a), ..col(header, "page.symbols", 1.0) };
    let columns = vec![
        ReportColumn { optional: true, ..col("Nothing", "\"\"", 1.0) },
        agg("Pages", Aggregate::Count),
        agg("Sum", Aggregate::Sum),
        agg("Most", Aggregate::Max),
        agg("Least", Aggregate::Min),
        agg("Mean", Aggregate::Avg),
        agg("All", Aggregate::List),
    ];
    let t = run_alone(&demo_project(), &ReportDef { groups: vec!["page.type".into()], columns, total: true, ..ReportDef::default() }).unwrap();
    assert_eq!(openecraft_core::report_blocks::form_totals(&t, &Default::default()), ["Pages", "Sum"]);
}

#[test]
fn an_aggregate_gives_what_the_function_of_the_format_language_gives() {
    let q = |x: f64, u: &str| Value::quantity(x, openecraft_core::format_lang::find_unit(u).unwrap());
    let sum = |values: Vec<Value>| combine(Aggregate::Sum, values);
    assert_eq!(sum(vec![Value::Text(String::new()), q(2.0, "m"), Value::Empty]).text(), "2 m", "a value that is not filled in is left out");
    assert_eq!(sum(vec![Value::Text(String::new())]), Value::Empty);
    assert_eq!(sum(vec![Value::List(vec![Value::Num(1.0), Value::Num(2.0)]), Value::Num(3.0)]), Value::Num(6.0), "a list adds its items");
    assert_eq!(sum(vec![q(20.0, "degC"), q(5.0, "degC")]).text(), q(25.0, "degC").text());
    assert_eq!(combine(Aggregate::Max, vec![q(900.0, "W"), q(1.5, "kW")]).text(), "1.5 kW");
    assert_eq!(combine(Aggregate::Min, vec![Value::Date(20), Value::Date(3)]), Value::Date(3));
    assert!(matches!(sum(vec![q(2.0, "m"), q(1.0, "W")]), Value::Error(_)), "lengths and powers have no sum");
    assert!(matches!(sum(vec![Value::Num(f64::MAX), Value::Num(f64::MAX)]), Value::Error(_)));
    let wrong = Value::Error("wrong".into());
    assert_eq!(sum(vec![Value::Num(1.0), wrong.clone()]), wrong, "the error of a value as it is");
}

/// Three pages whose names are the same power twice and another one.
fn powers() -> Project {
    let prj = Project { pages: ["1 kW", "2 kW", "1000 W"].iter().zip(1..).map(|(n, id)| Page::new(id, n, "", PageKind::Schematic)).collect(), ..Project::default() };
    prj
}

#[test]
fn equal_quantities_make_one_group_and_one_entry_of_a_list_in_every_unit() {
    let power = |x: f64, unit: &str| Value::quantity(x, UnitGroup::Power.unit(unit).unwrap());
    assert_eq!(key(&power(1.0, "kW")), key(&power(1000.0, "W")));
    assert_eq!(key(&power(0.7, "kW")), key(&power(700.0, "W")), "up to the rounding of converting it");
    assert_ne!(key(&power(1.0, "kW")), key(&power(1.0, "W")));
    assert_ne!(key(&power(1.0, "W")), key(&Value::Num(1.0)));

    let value = "if(page.name = \"2 kW\", 2 kW, if(page.name = \"1 kW\", 1 kW, 1000 W))";
    let count = ReportColumn { aggregate: Some(Aggregate::Count), ..col("Pages", "", 1.0) };
    let list = ReportColumn { aggregate: Some(Aggregate::List), ..col("Powers", value, 1.0) };
    let def = ReportDef { groups: vec![value.into()], columns: vec![col("Power", value, 1.0), count, list], total: true, ..ReportDef::default() };
    let t = run_alone(&powers(), &def).unwrap();
    assert_eq!(t.rows, [["1 kW", "2", "1 kW"], ["2 kW", "1", "2 kW"], ["", "3", "1 kW, 2 kW"]], "a count needs no format");
}

#[test]
fn a_blank_group_format_is_no_group_and_no_rows_have_no_total() {
    let count = || ReportColumn { aggregate: Some(Aggregate::Count), optional: true, ..col("Pages", "page.name", 1.0) };
    let def = ReportDef { groups: vec![" ".into()], columns: vec![col("Page", "page.name", 1.0), count()], total: true, ..ReportDef::default() };
    let t = run_alone(&powers(), &def).unwrap();
    assert_eq!((t.rows.len(), t.sum_rows), (4, 1), "a row per page and the total");
    let t = run_alone(&powers(), &ReportDef { filter: "page.name = \"none\"".into(), ..def }).unwrap();
    assert_eq!((t.rows.len(), t.targets.len(), t.sum_rows, t.headers.len()), (0, 0, 0, 1));
}

#[test]
fn a_name_the_objects_of_the_root_do_not_have_is_refused_wherever_it_stands() {
    let prj = demo_project();
    let name = || vec![col("Page", "page.name", 1.0)];
    let sort = vec![ReportSort { format: "page.symbolz".into(), descending: false }];
    let wrong = [
        ReportDef { filter: "page.symbolz > 0".into(), columns: name(), ..ReportDef::default() },
        ReportDef { sorts: sort, columns: name(), ..ReportDef::default() },
        ReportDef { columns: vec![col("Devices", "page.symbolz", 1.0)], ..ReportDef::default() },
        ReportDef { groups: vec!["page.symbolz".into()], columns: name(), ..ReportDef::default() },
        ReportDef { root: ReportRoot::Cable, columns: vec![col("Devices", "page.symbolz", 1.0)], ..ReportDef::default() },
    ];
    for def in wrong {
        let error = run_alone(&prj, &def).unwrap_err();
        assert!(error.contains("page.symbolz"), "{error}");
    }
    // Only some functions are terminals: their properties are no mistake in a filter of functions.
    let terminals = ReportDef { root: ReportRoot::Function, filter: "terminal.strip <> \"\"".into(), columns: vec![col("Strip", "terminal.strip", 1.0)], ..ReportDef::default() };
    let t = run_alone(&prj, &terminals).unwrap();
    assert!(!t.rows.is_empty() && t.rows.iter().all(|r| r[0].starts_with(['-', '=', '+'])), "{:?}", t.rows);
}

#[test]
fn a_sort_compares_all_rows_the_same_way() {
    let prj = Project { pages: ["10", "2a", "1.10", "9", "1.9", "-5", "-4x", "-3"].iter().zip(1..).map(|(n, id)| Page::new(id, n, "", PageKind::Schematic)).collect(), ..Project::default() };
    let def = ReportDef { sorts: vec![ReportSort { format: "page.name".into(), descending: false }], columns: vec![col("Page", "page.name", 1.0)], ..ReportDef::default() };
    let names: Vec<String> = run_alone(&prj, &def).unwrap().rows.into_iter().map(|mut r| r.remove(0)).collect();
    assert_eq!(names, ["-3", "-4x", "-5", "1.9", "1.10", "2a", "9", "10"]);

    let power = |x: f64, unit: &str| Value::quantity(x, UnitGroup::Power.unit(unit).unwrap());
    let (small, large) = (power(900.0, "W"), power(1.5, "kW"));
    assert!(all_amounts([&large, &Value::Empty, &small].into_iter()));
    assert_eq!(compare(&small, &large, true), Ordering::Less);
    assert_eq!(compare(&Value::Empty, &small, true), Ordering::Less);
    assert!(!all_amounts([&small, &Value::Num(1.0)].into_iter()), "a quantity and a number have no common value");
    assert!(!all_amounts([&Value::Num(1.0), &Value::Text("2".into())].into_iter()));
    assert!(!all_amounts([&Value::Empty].into_iter()));
}

#[test]
fn device_and_cable_rows_lead_to_their_main_function_and_definition_line_and_columns_mark_tags() {
    let prj = demo_project();
    let def = ReportDef {
        root: ReportRoot::Device,
        columns: vec![ReportColumn { tags: true, device_links: true, ..col("Device", "device.tag", 1.0) }, col("Text", "device.description", 1.0)],
        ..ReportDef::default()
    };
    let t = run_alone(&prj, &def).unwrap();
    assert_eq!((t.tag_columns.clone(), t.device_link_columns.clone()), (vec![0], vec![0]));
    for (row, target) in t.rows.iter().zip(&t.targets) {
        let (page, id) = target.unwrap_or_else(|| panic!("{} has a target", row[0]));
        let s = prj.pages[page].symbols.iter().find(|s| s.id == id).expect("a symbol");
        assert_eq!(s.tag, row[0]);
    }
    let mut prj = prj;
    let tag = prj.cables[0].tag.clone();
    let (id, last) = (prj.new_id(), prj.pages.len() - 1);
    let mut line = openecraft_core::model::CableDef { id, ..Default::default() };
    line.set_cable(tag);
    prj.pages[last].cable_defs.push(line);
    let cables = run_alone(&prj, &ReportDef { root: ReportRoot::Cable, columns: vec![col("Cable", "cable.tag", 1.0)], ..ReportDef::default() }).unwrap();
    assert!(!cables.rows.is_empty());
    for (row, target) in cables.rows.iter().zip(&cables.targets) {
        let defined = prj.pages.iter().enumerate().find_map(|(i, p)| p.cable_defs.iter().find(|d| d.cable == row[0]).map(|d| (i, d.id)));
        assert_eq!(*target, defined, "{}", row[0]);
    }
    assert!(cables.targets.contains(&Some((last, id))));
}

#[test]
fn a_device_row_leads_where_the_row_of_the_device_list_leads() {
    let def = ReportDef { root: ReportRoot::Device, columns: vec![col("Device", "device.tag", 1.0)], ..ReportDef::default() };
    let mut compared = 0;
    // The office lighting example has no device on a page, so its device list is empty.
    for prj in std::iter::once(demo_project()).chain(EXAMPLES.iter().map(|e| (e.build)())) {
        let list = table(&prj, &Analysis::build(&prj), ReportKind::DeviceList);
        let t = run_alone(&prj, &def).unwrap();
        let places: HashMap<&str, Target> = t.rows.iter().zip(&t.targets).map(|(r, target)| (r[0].as_str(), *target)).collect();
        for (row, target) in list.rows.iter().zip(&list.targets) {
            assert_eq!(places.get(row[0].as_str()), Some(target), "{}", row[0]);
            compared += 1;
        }
    }
    assert!(compared > 0);
}

#[test]
fn a_header_of_the_catalog_is_translated_and_the_same_text_of_a_user_is_not() {
    use openecraft_i18n::{with_lang, Lang};
    let mut prj = demo_project();
    let shipped = ReportDef { name: "pages".into(), columns: vec![col("Page", "page.name", 1.0)], ..ReportDef::default() };
    prj.forms.report_defs = vec![shipped.clone()];
    let read = Project::from_json(&prj.to_json()).unwrap();
    with_lang(Lang::De, || {
        assert_eq!(run_alone(&prj, &shipped).unwrap().header_texts(), ["Seite"]);
        assert_eq!(run_alone(&read, &read.forms.report_defs[0]).unwrap().header_texts(), ["Page"]);
    });
}

#[test]
fn the_target_moves_with_its_row_and_a_group_leads_to_its_first_object() {
    let prj = Project { pages: ["2", "1", "3"].iter().zip(1..).map(|(n, id)| Page::new(id, n, if *n == "2" { "b" } else { "a" }, PageKind::Schematic)).collect(), ..Project::default() };
    let sorts = vec![ReportSort { format: "page.name".into(), descending: false }];
    let def = ReportDef { sorts, columns: vec![col("Page", "page.name", 1.0)], total: true, ..ReportDef::default() };
    assert_eq!(run_alone(&prj, &def).unwrap().targets, [Some((1, 0)), Some((0, 0)), Some((2, 0)), None]);
    let grouped = ReportDef { groups: vec!["page.description".into()], ..def };
    assert_eq!(run_alone(&prj, &grouped).unwrap().targets, [Some((1, 0)), Some((0, 0)), None]);
}

#[test]
fn each_gives_a_row_per_element_of_a_set_read_at_the_element_then_at_the_object() {
    let prj = demo_project();
    let def = ReportDef {
        root: ReportRoot::Device,
        each: "connection_points".into(),
        columns: vec![col("Device", "tag", 1.0), col("Point", "name", 1.0), col("Number", "number", 1.0)],
        ..ReportDef::default()
    };
    let t = run_alone(&prj, &def).unwrap();
    let mut expected = Vec::new();
    for tag in prj.all_tags() {
        let obj = Object::Device(tag.clone());
        let names = match evaluate_text(&prj, &obj, "map(connection_points, name)").unwrap().value {
            Value::List(v) => v.into_iter().map(|v| v.text()).collect::<Vec<_>>(),
            v => vec![v.text()],
        };
        let numbers = match evaluate_text(&prj, &obj, "map(connection_points, number)").unwrap().value {
            Value::List(v) => v.into_iter().map(|v| v.text()).collect::<Vec<_>>(),
            v => vec![v.text()],
        };
        expected.extend(names.into_iter().zip(numbers).map(|(n, k)| vec![tag.clone(), n, k]));
    }
    assert!(expected.len() > prj.all_tags().len(), "devices have several connection points");
    assert_eq!(t.rows, expected);
    // A filter on the set, and a group over the elements with a count.
    let pe = ReportDef { each: "connection_points[kind = \"PE\"]".into(), groups: vec!["tag".into()], columns: vec![col("Device", "tag", 1.0), ReportColumn { aggregate: Some(Aggregate::Count), ..col("PE", "name", 1.0) }], ..def.clone() };
    let t = run_alone(&prj, &pe).unwrap();
    assert!(!t.rows.is_empty());
    for row in &t.rows {
        let n = evaluate_text(&prj, &Object::Device(row[0].clone()), "count(connection_points[kind = \"PE\"])").unwrap().value.text();
        assert_eq!(row[1], n, "{}", row[0]);
    }
    assert!(run_alone(&prj, &ReportDef { each: "connection_points[".into(), ..def }).is_err(), "a set that does not parse is refused");
}

#[test]
fn a_row_of_an_element_leads_to_its_symbol_and_shows_its_property_before_that_of_the_object() {
    let prj = demo_project();
    let each = |each: &str, columns| ReportDef { root: ReportRoot::Device, each: each.into(), columns, ..ReportDef::default() };
    let t = run_alone(&prj, &each("device_functions", vec![col("Device", "device.tag", 1.0), col("Text", "function_text", 1.0)])).unwrap();
    let mut seen = HashSet::new();
    for (row, target) in t.rows.iter().zip(&t.targets) {
        let (page, id) = target.expect("a place");
        let s = prj.pages[page].symbols.iter().find(|s| s.id == id).expect("a symbol");
        assert_eq!((&row[0], &row[1]), (&s.tag, &s.function_text));
        assert!(seen.insert(id), "a row per function");
    }
    let points = run_alone(&prj, &each("connection_points", vec![col("Device", "tag", 1.0)])).unwrap();
    assert!(!points.rows.is_empty());
    for (row, target) in points.rows.iter().zip(&points.targets) {
        let (page, id) = target.expect("a place");
        assert!(prj.pages[page].symbols.iter().any(|s| s.id == id && s.tag == row[0]));
    }
}

#[test]
fn names_are_checked_at_the_elements_and_a_set_that_fails_is_said() {
    let prj = demo_project();
    let def = |root, each: &str, format: &str| ReportDef { root, each: each.into(), columns: vec![col("Value", format, 1.0)], ..ReportDef::default() };
    assert!(run_alone(&prj, &def(ReportRoot::Device, "connection_points", "number")).is_ok());
    assert!(run_alone(&prj, &def(ReportRoot::Device, "connection_points", "number -- of the point")).is_ok());
    // Not `number`: at a device that is the number of its part.
    assert!(run_alone(&prj, &def(ReportRoot::Device, "connection_points", "kind")).is_ok());
    assert!(run_alone(&prj, &def(ReportRoot::Device, "", "kind")).is_err(), "no property of a device");
    assert!(run_alone(&prj, &def(ReportRoot::Device, "connection_points", "nubmer")).is_err());
    assert!(run_alone(&prj, &def(ReportRoot::Device, "connection_points[knid = 1]", "number")).is_err());
    assert!(run_alone(&prj, &def(ReportRoot::Device, "device.tag", "device.tag")).is_err(), "a property is no set");
    assert!(run_alone(&prj, &def(ReportRoot::Page, "connection_points", "page.name")).is_err(), "a page has no connection points");
    let none = run_alone(&prj, &def(ReportRoot::Device, "connection_points[number > 1000]", "number")).unwrap();
    assert!(none.rows.is_empty(), "no row for an empty set");
}

#[test]
fn a_set_of_thousands_of_elements_has_a_row_for_each() {
    let mut prj = demo_project();
    let points = |s: &openecraft_core::model::SymbolInst| prj.symbol(&s.sym).map_or(0, |d| d.pins.iter().filter(|p| !p.internal).count());
    let s = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| !s.tag.is_empty() && points(s) == 2).expect("a function of two points").clone();
    let tag = "-X999".to_string();
    for _ in 0..1500 {
        let copy = openecraft_core::model::SymbolInst { id: prj.new_id(), sym: s.sym.clone(), tag: tag.clone(), ..Default::default() };
        prj.pages[0].symbols.push(copy);
    }
    let def = ReportDef {
        root: ReportRoot::Device,
        filter: "device.tag = \"-X999\"".into(),
        each: "connection_points".into(),
        columns: vec![col("Point", "device.tag & \":\" & number & \" \" & kind & \" \" & page.name", 1.0)],
        ..ReportDef::default()
    };
    let t = run_alone(&prj, &def).unwrap();
    assert_eq!(t.rows.len(), 3000);
    assert!(t.rows.iter().all(|r| r[0].starts_with("-X999:")), "{:?}", t.rows[0]);
}

#[test]
fn each_part_of_a_device_is_a_row() {
    let prj = demo_project();
    let def = ReportDef { root: ReportRoot::Device, each: "device_parts".into(), columns: vec![col("Device", "tag", 1.0), col("Part", "part.number", 1.0)], ..ReportDef::default() };
    let t = run_alone(&prj, &def).unwrap();
    let expected: Vec<Vec<String>> = prj.all_tags().into_iter().flat_map(|tag| prj.devices.get(&tag).map(|d| d.parts.iter().map(|r| vec![tag.clone(), r.number.clone()]).collect::<Vec<_>>()).unwrap_or_default()).collect();
    assert!(!expected.is_empty());
    assert_eq!(t.rows, expected);
    // A reference belongs to a device.
    let devices = run_alone(&prj, &ReportDef { columns: vec![col("Device", "device.tag", 1.0)], ..def }).unwrap();
    assert!(devices.rows.iter().zip(&expected).all(|(row, e)| row[0] == e[0]));
}

#[test]
fn the_quantities_of_part_references_add_up_and_a_missing_part_keeps_its_number() {
    let mut prj = demo_project();
    let tag = prj.all_tags().into_iter().find(|t| prj.devices.contains_key(t)).expect("a device");
    let reference = |number: &str, count| openecraft_core::model::PartRef { number: number.into(), count, ..Default::default() };
    prj.devices.get_mut(&tag).unwrap().parts = vec![reference("NOT.IN.PROJECT", 3), reference("NOT.IN.PROJECT", 2), reference("NEITHER", 1)];
    let def = ReportDef {
        root: ReportRoot::Device,
        filter: format!("device.tag = \"{tag}\""),
        each: "device_parts".into(),
        groups: vec!["part.number".into()],
        columns: vec![col("Part", "part.number", 1.0), ReportColumn { aggregate: Some(Aggregate::Sum), ..col("Quantity", "quantity", 1.0) }],
        ..ReportDef::default()
    };
    assert_eq!(run_alone(&prj, &def).unwrap().rows, [["NOT.IN.PROJECT", "5"], ["NEITHER", "1"]]);
    let functions = ReportDef { each: "device_functions".into(), groups: Vec::new(), ..def };
    assert!(run_alone(&prj, &functions).is_err(), "a function has no quantity");
}

#[test]
fn a_cancelled_run_stops_and_a_check_reads_no_rows() {
    let prj = openecraft_core::sample::demo_project();
    let def = ReportDef { columns: vec![ReportColumn { format: "page.name".into(), ..ReportColumn::default() }], ..ReportDef::default() };
    let asked = std::cell::Cell::new(0);
    let cancel = || {
        asked.set(asked.get() + 1);
        asked.get() > 2
    };
    assert!(run_until(&prj, None, &def, &cancel).is_err());
    assert_eq!(asked.get(), 3, "no page is read after the cancel");
    assert_eq!(run_until(&prj, None, &def, &|| false).unwrap().rows, run_alone(&prj, &def).unwrap().rows);
    assert!(check(&prj, &def).is_ok());
    for bad in [ReportDef { filter: "page.name &".into(), ..def.clone() }, ReportDef { root: ReportRoot::Unknown("galaxy".into()), ..def }] {
        assert_eq!(check(&prj, &bad).unwrap_err(), run_alone(&prj, &bad).unwrap_err());
    }
}

/// The potential list as a definition over the nets of the analysis (not shipped: a long
/// `connection_points` value would exceed the formula's value limit).
fn potential_list() -> ReportDef {
    ReportDef {
        name: "potential_list".into(),
        root: ReportRoot::Net,
        filter: "named".into(),
        columns: vec![
            col("Potential", "name", 1.0),
            col("Type", "type", 1.2),
            col("Voltage", "voltage", 0.9),
            col("Colour", "color", 0.6),
            col("Cross-section", "cross_section", 0.9),
            col("Connection points", "connection_points", 4.0),
            col("Pages", "pages", 1.5),
        ],
        ..ReportDef::default()
    }
}

#[test]
fn the_potential_list_runs_from_a_definition_equal_to_its_function() {
    assert!(shipped(ReportKind::PotentialList).is_step(), "the potential list keeps its function");
    assert!(assert_same(&potential_list(), ReportKind::PotentialList) > 0, "some project has a potential");
}

#[test]
fn a_net_root_runs_alone_as_with_its_analysis_and_refuses_unknown_names() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let def = ReportDef { columns: vec![col("Net", "net.name", 1.0), col("Points", "connection_points", 1.0)], ..potential_list() };
    let alone = run_alone(&prj, &def).unwrap();
    assert!(!alone.rows.is_empty(), "the demo has potentials");
    assert_eq!(alone.rows, run(&prj, &an, &def).unwrap().rows);
    let all = run(&prj, &an, &ReportDef { filter: String::new(), ..def.clone() }).unwrap();
    assert_eq!(all.rows.len(), an.netlist.nets.len(), "without the filter a row per net");
    let rows = DerivedRows::of(&prj, &an, &ReportRoot::Net).unwrap();
    let net = Object::Derived(DerivedKind::Net, 0);
    let read = |obj: &Object, text: &str| evaluate_text_in(&prj, Some(&rows), obj, text).unwrap().value;
    assert_eq!(read(&net, "net.name"), read(&net, "name"));
    for text in ["nonsense", "device.tag", "pages[2]"] {
        assert!(matches!(read(&net, text), Value::Error(_)), "{text}");
    }
    assert_eq!(read(&net, "project.name"), evaluate_text(&prj, &Object::Project, "project.name").unwrap().value);
    // A definition is checked by the names of a net and the project, not by those of any object.
    let with = |format: &str| check(&prj, &ReportDef { columns: vec![col("X", format, 1.0)], ..def.clone() });
    for name in DerivedKind::Net.names() {
        assert!(with(name).is_ok() && with(&format!("net.{name}")).is_ok(), "{name}");
    }
    assert!(with("project.name").is_ok() && with("pi").is_ok());
    for text in ["nonsense", "net.nonsense", "device.tag", "tag", "plc.address", "connection_points.number"] {
        assert!(with(text).is_err(), "{text}");
    }
    assert!(check(&prj, &ReportDef { each: "connection_points".into(), ..def.clone() }).is_err(), "a net has no sets");
    let tag = prj.all_tags().into_iter().next().unwrap();
    assert!(matches!(read(&Object::Device(tag), "net.voltage"), Value::Error(_)), "a device has no net");
    assert!(run_alone(&prj, &ReportDef { root: ReportRoot::Device, filter: String::new(), columns: vec![col("Voltage", "net.voltage", 1.0)], ..def }).is_err());
}

#[test]
fn the_data_of_a_net_sorts_by_its_value_and_filters_the_same_in_every_language() {
    use openecraft_core::model::potentials::{PotentialDef, PotentialKind};
    use openecraft_i18n::{with_lang, Lang};
    assert_eq!(quantity_value("1 kV", UnitGroup::Voltage).kind(), "quantity");
    for text in ["400 V AC", "24V", "024 V", "2 x 1.5 mm²", "V", "x"] {
        assert_eq!(quantity_value(text, UnitGroup::Voltage), Value::Text(text.into()), "shown as it was typed");
    }
    assert_eq!(quantity_value("2.5 mm²", UnitGroup::Area), Value::Text("2.5 mm²".into()), "a quantity would show mm2");
    assert_eq!(quantity_value("", UnitGroup::Voltage), Value::Empty);
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let once = |name: &str| an.netlist.nets.iter().filter(|n| n.name == name).count() == 1;
    let names: Vec<String> = an.netlist.nets.iter().filter(|n| n.named && once(&n.name)).map(|n| n.name.clone()).take(3).collect();
    assert_eq!(names.len(), 3, "the demo has potentials");
    prj.potentials = names.iter().zip(["1 kV", "24 V", "400 V"]).map(|(name, v)| PotentialDef { name: name.clone(), kind: PotentialKind::Signal, voltage: v.into(), ..Default::default() }).collect();
    let def = ReportDef {
        root: ReportRoot::Net,
        filter: "named = true and kind = \"Signal\"".into(),
        sorts: vec![ReportSort { format: "voltage".into(), descending: false }],
        columns: vec![col("Voltage", "voltage", 1.0)],
        ..ReportDef::default()
    };
    for lang in [Lang::En, Lang::De] {
        let t = with_lang(lang, || run(&prj, &an, &def)).unwrap();
        assert_eq!(t.rows, [["24 V"], ["400 V"], ["1 kV"]], "{lang:?}");
        assert!(t.targets.iter().all(|t| t.is_some_and(|(page, id)| prj.pages[page].symbols.iter().any(|s| s.id == id))), "each leads to its symbol");
    }
}

/// The table a shipped definition has to give: that of the report function it replaced, with the tag columns of the
/// definition, which the functions did not name.
fn expected(prj: &Project, an: &Analysis, k: ReportKind) -> Table {
    let other_tag_columns = shipped(k).columns.iter().enumerate().filter(|(_, c)| c.tags).map(|(i, _)| i).collect();
    Table { other_tag_columns, ..function_table(prj, an, k) }
}

/// The table of the report function a shipped definition replaced, from the same cells.
fn function_table(prj: &Project, an: &Analysis, k: ReportKind) -> Table {
    use crate::reports::{pct_loop_cells, plc_cells, tubing_cells};
    match k {
        ReportKind::PlcAssignment => {
            let mut t = Table::with_widths(&[("PLC card", 1.0), ("Address", 1.0), ("Type", 0.8), ("Function text", 2.5), ("Connected to", 3.0), ("Location", 0.8)]);
            let points = openecraft_core::plc::points(prj, &an.netlist);
            points.iter().for_each(|p| t.push(plc_cells(p).into(), Some((p.page, p.id))));
            // Shown when a point has one.
            if points.iter().any(|p| !p.shown_symbolic().is_empty()) {
                t.headers.push("Symbolic address".into());
                t.widths.push(1.5);
                t.rows.iter_mut().zip(&points).for_each(|(row, p)| row.push(p.shown_symbolic().into()));
            }
            t
        }
        ReportKind::TubingList => {
            let mut t = Table::with_widths(&[("Type", 0.6), ("Nominal size", 0.7), ("Medium", 1.0), ("Part", 1.1), ("Pieces", 0.5), ("Total length (m)", 0.8), ("Bends", 0.5), ("Fittings", 2.2)]);
            fluid::tubing(prj, &an.routing.hoses(prj, &an.open)).iter().for_each(|m| t.push(tubing_cells(m).into(), None));
            t
        }
        ReportKind::PctLoops => {
            let mut t = Table::with_widths(&[("PCT loop", 0.6), ("Description", 1.6), ("Functions", 0.9), ("Measured variable", 0.9), ("Range", 0.9), ("Devices", 1.3), ("Status", 0.9)]);
            process::loops(prj, &an.index).iter().for_each(|l| t.push(pct_loop_cells(l).into(), l.target));
            t
        }
        ReportKind::TerminalConnections => terminal_table(prj, &an.connections),
        ReportKind::PinConnections => pin_table(prj, &an.connections),
        ReportKind::DeviceConnections => device_table(prj, &an.connections),
        ReportKind::CableConnections => cable_table(prj, &an.connections),
        ReportKind::TerminalStripOverview => strip_table(prj, &an.netlist, &an.open),
        ReportKind::TerminalLineup => lineup_table(prj),
        ReportKind::RoutingList => routing_table(prj, &an.routing),
        ReportKind::BundleList => bundle_table(&an.routing),
        ReportKind::SafetyFunctions => safety_table(prj),
        ReportKind::Verification => verification_table(prj, &an.connections),
        ReportKind::Inspection => openecraft_core::inspection::circuit_table(&openecraft_core::inspection::circuits(prj, &an.netlist, &an.connections)),
        ReportKind::InspectionSummary => openecraft_core::inspection::summary_table(&openecraft_core::inspection::Report::of(prj, &an.netlist, &an.connections)),
        ReportKind::InspectionSources => openecraft_core::inspection::source_table(&openecraft_core::inspection::sources(prj)),
        ReportKind::LoadCalculation => load_table(prj, &an.netlist),
        ReportKind::PowerSupplyBudget => budget_table(prj, &an.netlist),
        ReportKind::AssemblyRatings => assembly_table(prj, &an.netlist, &an.connections),
        _ => panic!("{k:?} is shipped: write down its table here"),
    }
}

// The old functions of the safety functions and the verification, as they were.

fn safety_table(prj: &Project) -> Table {
    use crate::reports::electrical_reports::num;
    let mut t = Table::with_widths(&[
        ("Safety function", 1.0),
        ("Subsystem", 0.9),
        ("Category", 0.5),
        ("DCavg (%)", 0.5),
        ("MTTFd (years)", 0.6),
        ("PFHd (1/h)", 0.6),
        ("PL", 0.6),
        ("Required", 0.6),
        ("Result", 0.7),
        ("Missing data", 1.8),
    ]);
    let missing = |r: &openecraft_core::safety::SubsystemResult| r.missing.iter().map(|t| t.text()).collect::<Vec<_>>().join("; ");
    let pfh = |p: Option<f32>| p.map(|p| format!("{p:.2e}")).unwrap_or_else(|| "–".into());
    for f in &prj.electrical.safety {
        let e = openecraft_core::safety::evaluate(prj, f);
        for (s, r) in f.subsystems.iter().zip(&e.subsystems) {
            t.push(
                vec![
                    f.name.clone(),
                    s.name.clone(),
                    s.category.map_or("–", |c| c.title()).into(),
                    num(r.dc, 0),
                    r.mttfd.map(|m| num(m, 1)).unwrap_or_else(|| "–".into()),
                    pfh(r.pfh),
                    r.pl_text(),
                    String::new(),
                    String::new(),
                    missing(r),
                ],
                None,
            );
        }
        t.push(
            vec![f.name.clone(), tr("Safety function").into(), String::new(), String::new(), String::new(), pfh(e.pfh), e.pl_text(), openecraft_core::safety::pl_text(Some(f.required)), e.verdict().title().into(), String::new()],
            None,
        );
    }
    t
}

fn verification_table(prj: &Project, conns: &[Connection]) -> Table {
    let mut t = Table::with_widths(&[("Rule set", 0.8), ("Rule", 2.0), ("Checked", 0.5), ("Violations", 0.5), ("Items", 1.6)]);
    for r in openecraft_core::rules::verify(prj, conns) {
        let mut items: Vec<String> = r.failed.iter().take(8).map(|i| i.label.clone()).collect();
        if r.failed.len() > 8 {
            items.push("…".into());
        }
        let target = r.failed.iter().find_map(|i| i.target.filter(|t| t.1 != 0));
        t.push(vec![r.set.clone(), r.check.message.clone(), r.checked.to_string(), r.failed.len().to_string(), items.join(", ")], target);
    }
    t
}

// The old functions of the load calculation, the load budget of the power supplies and the assembly ratings, as they
// were. The tables of the inspection and test report are those of its workbook (`openecraft_core::inspection`).

fn load_table(prj: &Project, nl: &Netlist) -> Table {
    use crate::reports::electrical_reports::num;
    let mut t = Table::with_widths(&[
        ("Device", 0.8),
        ("Kind", 1.0),
        ("Protective device", 0.8),
        ("Phases", 0.7),
        ("Power (kW)", 0.6),
        ("Apparent power (kVA)", 0.8),
        ("Current (A)", 0.6),
    ]);
    let c = openecraft_core::loads::calculate(prj, nl);
    for l in &c.loads {
        let phases = l.phases.iter().cloned().collect::<Vec<_>>().join(" ");
        t.push(vec![l.device.clone(), l.kind.title().into(), l.feeder.clone(), phases, num(l.power, 2), num(l.apparent, 2), num(l.current, 2)], Some(l.target));
    }
    for f in &c.feeders {
        t.push(vec![f.device.clone(), if f.diversity < 1.0 { tr_fmt!("Loads behind it: {} (diversity factor {})", f.loads, num(f.diversity, 2)) } else { tr_fmt!("Loads behind it: {}", f.loads) }, String::new(), String::new(), String::new(), num(f.rated, 1), num(f.current, 2)], Some(f.target));
    }
    let mut row = |label: String, kw: String, kva: String, a: String| t.push(vec![label, String::new(), String::new(), String::new(), kw, kva, a], None);
    row(tr("Installed").into(), num(c.installed.0, 2), num(c.installed.1, 2), String::new());
    row(tr_fmt!("Demand (diversity factor {})", num(c.diversity, 2)), String::new(), num(c.demand, 2), num(c.demand_current, 1));
    for (p, i) in &c.phases {
        row(tr_fmt!("Phase {}", p), String::new(), String::new(), num(*i, 2));
    }
    if c.phases.len() >= 3 {
        row(tr_fmt!("Unbalance {} %", num(c.unbalance, 0)), String::new(), String::new(), String::new());
    }
    t
}

fn budget_table(prj: &Project, nl: &Netlist) -> Table {
    use crate::reports::electrical_reports::num;
    let mut t = Table::with_widths(&[("Power supply", 0.8), ("Device", 0.8), ("Current (A)", 0.6), ("Rated current (A)", 0.7), ("Utilisation (%)", 0.7)]);
    for b in openecraft_core::loads::calculate(prj, nl).budgets {
        for (tag, i) in &b.loads {
            t.push(vec![b.device.clone(), tag.clone(), num(*i, 3), String::new(), String::new()], Some(b.target));
        }
        for tag in &b.without_data {
            t.push(vec![b.device.clone(), tag.clone(), "?".into(), String::new(), String::new()], Some(b.target));
        }
        t.push(vec![b.device.clone(), tr("Total").into(), num(b.current, 2), num(b.rated, 1), num(b.current / b.rated.max(0.01) * 100.0, 0)], Some(b.target));
    }
    t
}

/// The rating plate of each assembly (IEC 61439-2, 6.1) with what it is built into, as it was.
fn assembly_table(prj: &Project, nl: &Netlist, conns: &[Connection]) -> Table {
    let (amps, ka) = (|a: f32| format!("{a:.0}"), |a: f32| format!("{:.1}", a / 1000.0));
    let mut t = Table::with_widths(&[
        ("Assembly", 1.0),
        ("Rated voltage (V)", 0.6),
        ("Frequency (Hz)", 0.5),
        ("InA (A)", 0.5),
        ("RDF", 0.4),
        ("Icw (kA)", 0.6),
        ("Ipk (kA)", 0.5),
        ("Icc (kA)", 0.6),
        ("Degree of protection", 0.6),
        ("Form of separation", 0.6),
        ("Incoming", 1.0),
        ("Outgoing circuits (A)", 0.8),
        ("Ik max (kA)", 0.5),
        ("ip (kA)", 0.5),
    ]);
    let list = openecraft_core::assembly::assemblies(prj);
    let dash = || "–".to_string();
    let num = |v: f32, f: &dyn Fn(f32) -> String| if v > 0.0 { f(v) } else { dash() };
    let s = &prj.electrical.supply;
    for (a, v) in list.iter().zip(openecraft_core::assembly::verify(prj, nl, conns, &list)) {
        let r = &a.ratings;
        let icw = num(r.icw, &|x| tr_fmt!("{} for {} s", format!("{x}"), format!("{}", r.icw_seconds())));
        let icc = num(r.icc, &|x| if r.icc_protection > 0.0 { tr_fmt!("{} (protective device up to {} A)", format!("{x}"), amps(r.icc_protection)) } else { format!("{x}") });
        let incoming: Vec<String> = v.incoming.iter().map(|(tag, i)| format!("{tag} {} A", amps(*i))).collect();
        // The forms of separation of its sections (`crate::panel::separation`).
        let mut forms = Vec::new();
        for f in a.enclosures.iter().filter_map(|&ei| prj.layout.enclosures[ei].separation) {
            if !forms.contains(&f) {
                forms.push(f);
            }
        }
        let forms: Vec<String> = forms.into_iter().map(|f| f.title()).collect();
        let outgoing = if v.outgoing.is_empty() { dash() } else { tr_fmt!("{} × RDF {} = {}", amps(v.outgoing.iter().fold(0.0, |sum, o| sum + o.1)), format!("{}", v.diversity), amps(v.load)) };
        t.push(
            vec![
                a.name.clone(),
                num(s.voltage, &|x| format!("{x:.0}")),
                num(s.frequency, &|x| format!("{x:.0}")),
                num(r.current, &amps),
                if r.diversity > 0.0 { format!("{}", r.diversity) } else { tr("by table 101").to_string() },
                icw,
                num(r.ipk, &|x| format!("{x}")),
                icc,
                if r.ip.trim().is_empty() { dash() } else { r.ip.trim().to_string() },
                if forms.is_empty() { dash() } else { forms.join(", ") },
                if incoming.is_empty() { dash() } else { incoming.join(", ") },
                outgoing,
                v.ik.map(|x| ka(x.0)).unwrap_or_else(dash),
                v.ik.map(|x| ka(x.1)).unwrap_or_else(dash),
            ],
            None,
        );
    }
    t
}

// The old functions of the reports on terminal strips, as they were.

/// The strips on the rail element by element: position, part, width and where the
/// element sits along the strip.
fn lineup_table(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        ("Strip", 0.7),
        ("Pos", 0.4),
        ("Element", 1.0),
        ("Designation", 0.8),
        ("Jumper", 0.5),
        ("Part number", 1.6),
        ("Width (mm)", 0.7),
        ("Position (mm)", 1.0),
    ]);
    for strip in openecraft_core::strips::strip_tags(prj) {
        let numbers = openecraft_core::strips::jumper_numbers(prj, &strip);
        let terms = openecraft_core::strips::terminals(prj, &strip);
        let mut x = 0.0;
        for (i, e) in openecraft_core::strips::strip_layout(prj, &strip).into_iter().enumerate() {
            let (title, label, target) = match &e.kind {
                openecraft_core::strips::ElementKind::Terminal(l) => {
                    let target = terms.iter().find(|t| &t.label == l).map(|t| (t.page, t.id));
                    (tr("Terminal"), l.clone(), target)
                }
                openecraft_core::strips::ElementKind::Spare(l) => (tr("Spare terminal"), l.clone(), None),
                openecraft_core::strips::ElementKind::EndBracket => (tr("End bracket"), String::new(), None),
                openecraft_core::strips::ElementKind::EndPlate => (tr("End plate"), String::new(), None),
            };
            let jumper = e.at_level(1).and_then(|l| numbers.get(l)).filter(|j| **j > 0).map(|j| j.to_string()).unwrap_or_default();
            let row = vec![
                strip.clone(),
                (i + 1).to_string(),
                title.into(),
                label,
                jumper,
                e.part.clone(),
                format!("{:.1}", e.width),
                format!("{:.1} – {:.1}", x, x + e.width),
            ];
            x += e.width;
            t.push(row, target);
        }
    }
    t
}

/// One row per strip: terminals, spares, connected terminals, jumpers, length on the
/// rail, parts and pages.
fn strip_table(prj: &Project, nl: &Netlist, open: &Netlist) -> Table {
    let mut t = Table::with_widths(&[
        ("Strip", 0.7),
        ("Description", 1.5),
        ("Enclosure", 0.7),
        ("Terminals", 0.6),
        ("Spare", 0.5),
        ("Connected", 0.6),
        ("Jumpers", 0.5),
        ("Length (mm)", 0.7),
        ("Parts", 1.6),
        ("Pages", 1.0),
    ]);
    for strip in openecraft_core::strips::strip_tags(prj) {
        let terms = openecraft_core::strips::terminals(prj, &strip);
        let rows = openecraft_core::strips::rows(prj, &strip, nl, open);
        let layout = openecraft_core::strips::strip_layout(prj, &strip);
        let spares = prj.strips.get(&strip).map(|d| d.spares).unwrap_or(0);
        let connected = rows.iter().filter(|r| r.terminal.is_some() && !(r.external.is_empty() && r.internal.is_empty())).count();
        let mut parts: BTreeMap<&str, usize> = BTreeMap::new();
        for e in layout.iter().filter(|e| !e.part.is_empty()) {
            *parts.entry(e.part.as_str()).or_default() += 1;
        }
        let parts: Vec<String> = parts.iter().map(|(p, n)| if *n > 1 { format!("{n}× {p}") } else { p.to_string() }).collect();
        let mut pages: Vec<String> = terms.iter().map(|t| prj.pages[t.page].name.clone()).collect();
        pages.dedup();
        let enclosure = prj.layout.find_device(&strip).map(|(e, _)| prj.layout.enclosures[e].name.clone()).unwrap_or_default();
        let length: f32 = layout.iter().map(|e| e.width).sum();
        t.push(
            vec![
                strip.clone(),
                prj.devices.get(&strip).map(|d| d.description.clone()).unwrap_or_default(),
                enclosure,
                terms.len().to_string(),
                spares.to_string(),
                connected.to_string(),
                openecraft_core::strips::strip_jumpers(prj, &strip).len().to_string(),
                format!("{length:.1}"),
                parts.join(", "),
                pages.join(", "),
            ],
            terms.first().map(|t| (t.page, t.id)),
        );
    }
    t
}

fn routing_table(prj: &Project, r: &openecraft_core::routing3d::Routing) -> Table {
    let mut t = Table::with_widths(&[
        ("Kind", 0.5),
        ("Designation", 1.2),
        ("From", 1.0),
        ("To", 1.0),
        ("Class", 0.6),
        ("Enclosures", 0.9),
        ("Length (mm)", 0.7),
        ("Cut length (mm)", 0.7),
        ("Free air (mm)", 0.6),
        ("Bundles", 0.5),
        ("Status", 1.2),
    ]);
    for (i, it) in r.items.iter().enumerate() {
        let names: Vec<&str> = it.enclosures.iter().filter_map(|&k| prj.layout.enclosures.get(k)).map(|e| e.name.as_str()).collect();
        let routed = it.whole();
        let mm = |v: f32| if routed { format!("{v:.0}") } else { "–".into() };
        let cells = vec![
            it.kind.title().into(),
            it.label.clone(),
            it.ends[0].tag.clone(),
            it.ends[1].tag.clone(),
            it.class.title().into(),
            names.join(" / "),
            mm(it.length),
            mm(it.cut),
            mm(it.free),
            r.bundles_of(i).len().to_string(),
            it.status_text(),
        ];
        t.push(cells, None);
    }
    t
}

fn bundle_table(r: &openecraft_core::routing3d::Routing) -> Table {
    let mut t = Table::with_widths(&[("Bundle", 0.5), ("Items", 0.5), ("Diameter (mm)", 0.7), ("Length (mm)", 0.7), ("Classes", 1.0), ("Branches", 0.6), ("Cable ties", 0.6), ("Contents", 3.0)]);
    for (bi, b) in r.bundles.iter().enumerate() {
        let classes: Vec<&str> = b.classes.iter().map(|c| c.title()).collect();
        let branches = r.branches.iter().filter(|x| x.bundles.contains(&bi)).count();
        let labels: Vec<&str> = b.items.iter().map(|&i| r.items[i].label.as_str()).collect();
        let cells = vec![format!("B{}", bi + 1), b.items.len().to_string(), format!("{:.1}", b.diameter), format!("{:.0}", b.length), classes.join(", "), branches.to_string(), b.ties.len().to_string(), labels.join(", ")];
        t.push(cells, None);
    }
    t
}

/// The field cable routing as a definition: it keeps its function, which is more than twice as fast.
fn field_routing() -> ReportDef {
    ReportDef {
        name: "field_routing".into(),
        root: ReportRoot::FieldCable,
        columns: vec![
            ReportColumn { tags: true, ..col("Cable", "cable", 0.8) },
            ReportColumn { tags: true, ..col("From", "from", 1.0) },
            ReportColumn { tags: true, ..col("To", "to", 1.0) },
            col("Class", "class", 0.6),
            col("Route", "route", 2.6),
            col("Network (m)", "network_text", 0.7),
            col("Length (m)", "length_text", 0.7),
            col("Cut length (m)", "cut_length_text", 0.7),
            col("Status", "status", 1.4),
        ],
        ..ReportDef::default()
    }
}

/// The equipotential bonding as a definition: it keeps its function, which is more than twice as fast.
fn bonding() -> ReportDef {
    ReportDef {
        name: "bonding".into(),
        root: ReportRoot::Bonding,
        columns: vec![
            col("From", "from", 1.2),
            col("To", "to", 1.2),
            col("Kind", "kind", 1.2),
            col("Cross-section", "cross_section", 0.7),
            col("Length (m)", "length_text", 0.6),
            col("Part", "if(point, state, part)", 1.0),
        ],
        ..ReportDef::default()
    }
}

#[test]
fn the_field_routing_and_the_bonding_run_from_definitions_equal_to_their_functions() {
    use openecraft_i18n::{with_lang, Lang};
    let prj = field_plant();
    let an = Analysis::build(&prj);
    for (k, def) in [(ReportKind::FieldRouting, field_routing()), (ReportKind::Bonding, bonding())] {
        assert!(shipped(k).is_step(), "{k:?} keeps its function");
        assert_same(&def, k);
        for lang in [Lang::En, Lang::De] {
            let (new, old) = with_lang(lang, || (run(&prj, &an, &def).unwrap(), table(&prj, &an, k)));
            assert!(!old.rows.is_empty(), "{k:?}");
            assert_eq!(new, old, "{k:?} {lang:?}");
        }
    }
}

/// The times behind which reports of routes run from definitions: the routing and bundle lists on the example with the
/// most routes, the field cable routing and the bonding on [`field_plant`] with 3000 cables and bonds. Median of three.
/// `cargo test -p openecraft-analysis --lib route_reports_against -- --ignored --nocapture` (add `--release` for an
/// optimised build).
#[test]
#[ignore = "timing, run by hand"]
fn time_the_route_reports_against_their_functions() {
    use std::time::Instant;
    let ms = |f: &dyn Fn() -> Table| {
        let mut times: Vec<f64> = (0..3).map(|_| {
            let at = Instant::now();
            drop(f());
            at.elapsed().as_secs_f64() * 1000.0
        }).collect();
        times.sort_by(f64::total_cmp);
        times[1]
    };
    let (prj, an) = EXAMPLES.iter().map(|e| {
        let p = (e.build)();
        let an = Analysis::build(&p);
        (p, an)
    }).max_by_key(|(_, an)| an.routing.items.len()).unwrap();
    for k in [ReportKind::RoutingList, ReportKind::BundleList] {
        let def = shipped(k);
        let (new, old) = (ms(&|| run(&prj, &an, &def).unwrap()), ms(&|| expected(&prj, &an, k)));
        println!("{k:?}: {} rows, definition {new:.1} ms, function {old:.1} ms, {:.2}x", expected(&prj, &an, k).rows.len(), new / old);
    }
    let mut prj = field_plant();
    let bond = prj.field.bonds[0].clone();
    prj.field.bonds = (0..3000).map(|i| openecraft_core::field::Bond { id: i + 1, ..bond.clone() }).collect();
    let mut an = Analysis::build(&prj);
    an.field.cables = vec![an.field.cables[0].clone(); 3000];
    for (k, def) in [(ReportKind::FieldRouting, field_routing()), (ReportKind::Bonding, bonding())] {
        let (new, old) = (ms(&|| run(&prj, &an, &def).unwrap()), ms(&|| table(&prj, &an, k)));
        println!("{k:?}: {} rows, definition {new:.1} ms, function {old:.1} ms, {:.2}x", table(&prj, &an, k).rows.len(), new / old);
    }
}

/// The demo with a route network: a tray and a free run from +CAB1 to the motor -M1, which a field cable takes, a bond
/// and a conductive outline that no bond reaches.
fn field_plant() -> Project {
    use openecraft_core::field::{Bond, BondKind, Node, Outline, Place, Segment, SegmentKind};
    let mut prj = demo_project();
    let node = |prj: &mut Project, name: &str, x: f32, z: f32| {
        let id = prj.new_id();
        prj.field.nodes.push(Node { id, name: name.into(), x, y: 0.0, z });
        id
    };
    let (cab, j, m) = (node(&mut prj, "CAB", 0.0, 0.0), node(&mut prj, "J1", 10.0, 0.0), node(&mut prj, "M", 10.0, 2.0));
    for (name, a, b, kind) in [("T1", cab, j, SegmentKind::Tray), ("F1", j, m, SegmentKind::Free)] {
        let id = prj.new_id();
        prj.field.segments.push(Segment { id, name: name.into(), a, b, kind, ..Default::default() });
    }
    prj.field.places.push(Place { tag: "+CAB1".into(), node: cab, drop: 0.0, ..Default::default() });
    prj.field.places.push(Place { tag: "-M1".into(), node: m, drop: 1.0, ..Default::default() });
    let outline = prj.new_id();
    prj.field.outlines.push(Outline { id: outline, name: "+M1".into(), points: vec![[8.0, -2.0], [12.0, -2.0], [12.0, 2.0], [8.0, 2.0]], conductive: true, ..Default::default() });
    prj.field.bonds.push(Bond { id: 1, a: "MET".into(), b: "+CAB1".into(), kind: BondKind::Main, cross_section: "16".into(), length: 3.04, part: "H07V-K 16".into() });
    prj
}

/// The columns of a connection report at connection points.
fn point_columns(first: [(&'static str, f32); 3]) -> Table {
    let rest = [("Target", 1.5), ("Wire no.", 0.7), ("Cable", 0.7), ("Core", 0.5), ("Colour", 0.5), ("Cross-section", 0.8), ("Page", 0.7)];
    Table::with_widths(&first.into_iter().chain(rest).collect::<Vec<_>>())
}

/// The rows of one connection point: the connections of each of its pins in their order, or one row without a target.
fn push_point(t: &mut Table, prj: &Project, conns: &[Connection], lead: &[String], sides: &[(PinRef, &str)]) {
    let place = |pin: PinRef| Some((pin.page, prj.pages[pin.page].symbols[pin.sym].id));
    let before = t.rows.len();
    for (pin, side) in sides {
        for c in conns.iter().filter(|c| c.a == *pin || c.b == *pin) {
            let other = if c.a == *pin { c.b } else { c.a };
            let mut row = lead.to_vec();
            row.extend((!side.is_empty()).then(|| side.to_string()));
            row.extend([pin_designation(prj, other), c.number.clone(), c.cable.clone(), c.core.clone(), c.color.clone(), c.cross_section.clone()]);
            row.push(crate::reports::pin_place(prj, other));
            t.push(row, place(*pin));
        }
    }
    if t.rows.len() == before {
        let mut row = lead.to_vec();
        row.resize(t.headers.len(), String::new());
        t.push(row, sides.first().and_then(|(p, _)| place(*p)));
    }
}

fn terminal_table(prj: &Project, conns: &[Connection]) -> Table {
    let mut t = point_columns([("Strip", 0.7), ("Terminal", 0.6), ("Side", 0.7)]);
    for strip in openecraft_core::strips::strip_tags(prj) {
        for term in openecraft_core::strips::terminals(prj, &strip) {
            let def = prj.symbol(&prj.pages[term.page].symbols[term.sym].sym);
            let mut sides = Vec::new();
            for (bottom, name) in [(false, tr("External")), (true, tr("Internal"))] {
                let pins = def.as_ref().map_or(vec![usize::from(bottom)], |d| d.side_pins(bottom));
                sides.extend(pins.into_iter().map(|pin| (PinRef { page: term.page, sym: term.sym, pin }, name)));
            }
            push_point(&mut t, prj, conns, &[strip.clone(), term.key.clone()], &sides);
        }
    }
    t
}

fn pin_table(prj: &Project, conns: &[Connection]) -> Table {
    use openecraft_core::plugs;
    use openecraft_core::symbols::PinKind;
    let mut t = point_columns([("Plug", 0.7), ("Pin", 0.5), ("Side", 0.8)]);
    for plug in plugs::plug_tags(prj) {
        for label in plugs::designations(prj, &plug) {
            let mut sides = Vec::new();
            for p in plugs::pins(prj, &plug).iter().filter(|p| p.label == label) {
                let pin = |pin| PinRef { page: p.page, sym: p.sym, pin };
                match p.kind {
                    PinKind::Pair => sides.extend([(pin(0), tr("Socket side")), (pin(1), tr("Pin side"))]),
                    PinKind::Female => sides.push((pin(0), tr("Socket side"))),
                    PinKind::Male => sides.push((pin(0), tr("Pin side"))),
                }
            }
            push_point(&mut t, prj, conns, &[plug.clone(), label], &sides);
        }
    }
    t
}

fn device_table(prj: &Project, conns: &[Connection]) -> Table {
    use openecraft_core::symbols::Func;
    let mut t = point_columns([("Device", 0.8), ("Connection point", 0.8), ("Function", 1.2)]);
    let mut tags: Vec<&String> = prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| &p.symbols).map(|s| &s.tag).filter(|t| !t.is_empty()).collect();
    tags.sort_by(|a, b| openecraft_core::model::natural_cmp(a, b).then(a.cmp(b)));
    tags.dedup();
    for tag in tags {
        for (page, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
            for (sym, s) in pg.symbols.iter().enumerate().filter(|(_, s)| &s.tag == tag) {
                let Some(def) = prj.symbol(&s.sym) else { continue };
                if matches!(def.func, Func::Terminal | Func::Plug(_) | Func::Overview | Func::Potential | Func::Interruption | Func::Junction | Func::Graphic) {
                    continue;
                }
                for pin in 0..def.pins.len() {
                    let at = PinRef { page, sym, pin };
                    let full = pin_designation(prj, at);
                    let point = full.strip_prefix(tag.as_str()).map(|p| p.trim_start_matches(':')).unwrap_or(&full).to_string();
                    push_point(&mut t, prj, conns, &[tag.clone(), point, tr(def.name).to_string()], &[(at, "")]);
                }
            }
        }
    }
    t
}

fn cable_table(prj: &Project, conns: &[Connection]) -> Table {
    let mut t = Table::with_widths(&[
        ("Cable", 0.8),
        ("Type", 1.1),
        ("Length (m)", 0.6),
        ("Source", 1.4),
        ("Core", 0.6),
        ("Target", 1.4),
        ("Wire no.", 0.7),
        ("Potential", 0.9),
        ("Cross-section", 0.8),
    ]);
    for cable in crate::reports::sorted_cables(prj) {
        let used = openecraft_core::cable_ends::connections_of(prj, conns, &cable.tag);
        let length = if cable.length > 0.0 { format!("{}", cable.length) } else { String::new() };
        let mut cores = cable.core_list();
        for c in &used {
            if !cores.contains(&c.core) {
                cores.push(c.core.clone());
            }
        }
        for core in cores {
            let lead = [cable.tag.clone(), cable.cable_type.clone(), length.clone()];
            let on_core: Vec<&Connection> = used.iter().filter(|c| c.core == core).collect();
            if on_core.is_empty() {
                let cells = [String::new(), core.clone(), String::new(), String::new(), tr("Reserve").into(), cable.cross_section.clone()];
                t.push(lead.iter().cloned().chain(cells).collect(), None);
            }
            for c in on_core {
                let cs = if c.cross_section.is_empty() { &cable.cross_section } else { &c.cross_section };
                let cells = [pin_designation(prj, c.a), core.clone(), pin_designation(prj, c.b), c.number.clone(), c.potential.clone(), cs.clone()];
                t.push(lead.iter().cloned().chain(cells).collect(), crate::reports::connection_target(prj, c));
            }
        }
    }
    t
}

/// A project with what the connection reports tell apart: strips and plugs over several pages, terminals with two clamps
/// on a side, with levels, jumpers and without wires, pins of a plug drawn apart, pages of other types in and outside the
/// analysis, and cables with reserve cores, with one tag twice and without a tag.
#[allow(deprecated)]
fn connection_values() -> Project {
    use openecraft_core::geom::p;
    use openecraft_core::model::page_types::PageType;
    use openecraft_core::model::{Cable, SymbolInst, Wire};
    let mut prj = Project::default();
    prj.info.name = "connections".into();
    for (name, kind, page_type) in [("2", PageKind::Schematic, ""), ("3", PageKind::Schematic, "draft"), ("4", PageKind::Overview, "wired")] {
        let id = prj.new_id();
        let mut page = Page::new(id, name, "", kind);
        page.type_key = page_type.into();
        prj.pages.push(page);
    }
    prj.page_types.push(PageType { key: "draft".into(), base: "schematic".into(), ..Default::default() });
    prj.page_types.push(PageType { key: "wired".into(), base: "overview".into(), analysed: true, ..Default::default() });
    let symbols = [
        (0, "pot_24", 100.0, 76.0, "", "+24V"),
        (0, "term", 100.0, 100.0, "-X1", "10"),
        (0, "coil", 100.0, 120.0, "-K1", ""),
        (0, "coil", 136.0, 80.0, "-K3", ""),
        (0, "coil", 144.0, 80.0, "-K4", ""),
        (0, "term_4", 140.0, 100.0, "-X1", "2"),
        (0, "coil", 136.0, 120.0, "-K5", ""),
        (0, "term", 180.0, 100.0, "-X1", "1"),
        (0, "term_pe", 190.0, 100.0, "-X1", "PE"),
        (0, "pot_24", 220.0, 76.0, "", "+48V"),
        (0, "plug_pair", 220.0, 100.0, "-X10", "1"),
        (0, "coil", 220.0, 120.0, "-K6", ""),
        (0, "coil", 250.0, 80.0, "-K7", ""),
        (0, "plug_f", 250.0, 100.0, "-X10", "2"),
        (0, "plug_m", 270.0, 100.0, "-X10", "2"),
        (0, "coil", 270.0, 120.0, "-K8", ""),
        (0, "plug_pair", 300.0, 100.0, "-X10", "3"),
        (1, "coil", 100.0, 80.0, "-K9", ""),
        (1, "term", 100.0, 100.0, "-X1", "3"),
        (1, "coil", 100.0, 120.0, "-K1", ""),
        (1, "term", 140.0, 100.0, "-X1", "5"),
        (1, "term", 160.0, 100.0, "-X1", "5"),
        (1, "plug_pair", 220.0, 100.0, "-X10", "10"),
        (2, "term", 100.0, 100.0, "-X1", "99"),
        (2, "coil", 100.0, 120.0, "-K99", ""),
        (3, "term", 100.0, 100.0, "-X1", "98"),
        (3, "coil", 100.0, 120.0, "-K98", ""),
    ];
    for (page, sym, x, y, tag, label) in symbols {
        let id = prj.new_id();
        let pins = prj.symbol(sym).unwrap().pins.iter().map(|x| x.label.to_string()).collect();
        prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), pos: p(x, y), tag: tag.into(), label: label.into(), pins, ..Default::default() });
    }
    // The second terminal 5 is on another level.
    prj.pages[1].symbols[4].level = Some(2);
    let wires = [
        (0, 100.0, 80.0, 96.0, "", "", "01", "2,5 mm²"),
        (0, 100.0, 104.0, 116.0, "-W1", "1", "1.20", ""),
        (0, 136.0, 84.0, 96.0, "-W1", "2", "007", "1.50"),
        (0, 144.0, 84.0, 96.0, "-W1", "X", "true", ""),
        (0, 136.0, 104.0, 116.0, "-W2", "1", "", "1/4\""),
        (0, 220.0, 80.0, 96.0, "", "", "1e3", ""),
        (0, 220.0, 104.0, 116.0, "", "", "", ""),
        (0, 250.0, 84.0, 96.0, "", "", "", ""),
        (0, 270.0, 104.0, 116.0, "", "", "", ""),
        (1, 100.0, 84.0, 96.0, "-W2", "2", "", ""),
        (1, 100.0, 104.0, 116.0, "", "", "", ""),
        (2, 100.0, 104.0, 116.0, "", "", "", ""),
        (3, 100.0, 104.0, 116.0, "", "", "", ""),
    ];
    for (page, x, y1, y2, cable, core, number, cross_section) in wires {
        let id = prj.new_id();
        let wire = Wire { id, a: p(x, y1), b: p(x, y2), cable: cable.into(), core: core.into(), number: number.into(), cross_section: cross_section.into(), ..Default::default() };
        prj.pages[page].wires.push(wire);
    }
    for (tag, cores, length, cable_type) in [("-W10", "1 2", 0.1, "007"), ("-W2", "1 2", 1e7, ""), ("-W1", "1 2 3", 12.3, "1.20"), ("-W1", "9", 0.0, ""), ("", "", 100.3, "bare")] {
        let id = prj.new_id();
        prj.cables.push(Cable { id, tag: tag.into(), cores: cores.into(), length, cable_type: cable_type.into(), cross_section: "1.5".into(), ..Default::default() });
    }
    for t in ["1", "3"] {
        openecraft_core::strips::set_jumper(&mut prj, "-X1", t, 1);
    }
    prj
}

#[test]
fn the_connection_reports_have_the_unused_points_and_leave_the_pages_outside_the_analysis_out() {
    let prj = connection_values();
    let an = Analysis::build(&prj);
    let rows = |k: ReportKind| {
        let t = run(&prj, &an, &shipped(k)).unwrap();
        assert_eq!(t, expected(&prj, &an, k), "{k:?}");
        t.rows
    };
    let cells = |rows: &[Vec<String>], of: &str, columns: [usize; 3]| -> Vec<[String; 3]> { rows.iter().filter(|r| r[1] == of).map(|r| columns.map(|c| r[c].clone())).collect() };
    let terminals = rows(ReportKind::TerminalConnections);
    let keys: Vec<&str> = terminals.iter().map(|r| r[1].as_str()).collect();
    assert_eq!(keys.iter().filter(|k| **k == "2").count(), 3, "two clamps outside, one wire inside: {keys:?}");
    assert!(keys.contains(&"98") && keys.contains(&"5") && keys.contains(&"5@2") && !keys.contains(&"99"), "{keys:?}");
    assert_eq!(cells(&terminals, "1", [0, 2, 3]), [["-X1", "", ""]], "a terminal without a wire");
    // The connections leave potentials out (`netlist::chained_pins`), so the wire from +24V is no row of its own.
    assert_eq!(cells(&terminals, "10", [2, 3, 5]), [["Internal", "-K1:A1", "-W1"]]);
    let pins = rows(ReportKind::PinConnections);
    assert_eq!(cells(&pins, "2", [0, 2, 3]), [["-X10", "Socket side", "-K7:A2"], ["-X10", "Pin side", "-K8:A1"]], "both halves of a pin");
    assert_eq!(cells(&pins, "3", [0, 2, 3]), [["-X10", "", ""]]);
    let devices = rows(ReportKind::DeviceConnections);
    assert!(devices.iter().any(|r| r[0] == "-K98") && !devices.iter().any(|r| r[0] == "-K99"));
    assert!(devices.iter().any(|r| r[0] == "-K1" && r[1] == "A2" && r[3].is_empty()), "an unused connection point");
    let cables = rows(ReportKind::CableConnections);
    assert!(cables.iter().any(|r| r[0] == "-W1" && r[2] == "12.3" && r[4] == "3" && r[7] == "Reserve"), "{cables:?}");
    assert!(cables.iter().any(|r| r[0].is_empty() && !r[3].is_empty()), "a cable without a tag has what is on no cable");
    assert!(cables.iter().any(|r| r[0] == "-W2" && r[2] == "10000000"), "{cables:?}");
}

#[test]
fn the_data_at_connection_points_and_cores_is_the_same_in_every_language() {
    use openecraft_i18n::{with_lang, Lang};
    let prj = connection_values();
    let an = Analysis::build(&prj);
    for lang in [Lang::En, Lang::De] {
        let found = |root: ReportRoot, filter: &str, format: &str| {
            let def = ReportDef { root, filter: filter.into(), columns: vec![col("X", format, 1.0)], ..ReportDef::default() };
            with_lang(lang, || run(&prj, &an, &def)).unwrap().rows.concat()
        };
        assert_eq!(found(ReportRoot::Terminal, "side_code = \"internal\" and terminal.terminal = \"10\"", "target"), ["-K1:A1"], "{lang:?}");
        assert_eq!(found(ReportRoot::PlugPin, "side_code = \"pin\" and pin = \"2\"", "plug_pin.target"), ["-K8:A1"], "{lang:?}");
        assert_eq!(found(ReportRoot::ConnectionPoint, "symbol = \"coil\" and device = \"-K7\"", "connection_point.point"), ["A1", "A2"], "{lang:?}");
        assert_eq!(found(ReportRoot::CableCore, "reserve and type = \"1.20\" and length > 10 m", "cable_core.core"), ["3"], "{lang:?}");
        assert_eq!(found(ReportRoot::CableCore, "cable = \"-W10\" and core = \"1\"", "length"), ["0.1 m"], "{lang:?}");
    }
    for (root, other) in [(ReportRoot::Terminal, "plug"), (ReportRoot::PlugPin, "strip"), (ReportRoot::ConnectionPoint, "side"), (ReportRoot::CableCore, "page")] {
        let kind = root.derived().unwrap();
        let with = |format: &str| check(&prj, &ReportDef { root: root.clone(), columns: vec![col("X", format, 1.0)], ..ReportDef::default() });
        for name in kind.names() {
            assert!(with(name).is_ok() && with(&format!("{}.{name}", kind.key())).is_ok(), "{root:?} {name}");
        }
        assert!(with(other).is_err() && with("net.name").is_err(), "{root:?}");
    }
}

#[test]
fn the_data_of_routes_field_cables_and_the_bonding_is_the_same_in_every_language() {
    use openecraft_i18n::{with_lang, Lang};
    let prj = field_plant();
    let an = Analysis::build(&prj);
    let routed = EXAMPLES.iter().map(|e| (e.build)()).find(|p| !Analysis::build(p).routing.bundles.is_empty()).expect("an example with bundles");
    let routed_an = Analysis::build(&routed);
    for lang in [Lang::En, Lang::De] {
        let found = |prj: &Project, an: &Analysis, root: ReportRoot, filter: &str, format: &str| {
            let def = ReportDef { root, filter: filter.into(), columns: vec![col("X", format, 1.0)], ..ReportDef::default() };
            with_lang(lang, || run(prj, an, &def)).unwrap().rows.concat()
        };
        assert_eq!(found(&prj, &an, ReportRoot::FieldCable, "routed and length > 10 m", "field_cable.cable"), ["-W1"], "{lang:?}");
        assert_eq!(found(&prj, &an, ReportRoot::Bonding, "point = false", "bonding.from"), ["MET"], "{lang:?}");
        assert_eq!(found(&prj, &an, ReportRoot::Bonding, "point and bonded = false", "from"), ["+M1", "T1"], "{lang:?}");
        assert_eq!(found(&prj, &an, ReportRoot::Bonding, "length > 3 m", "length_text"), ["3.0"], "{lang:?}");
        let in_bundles = found(&routed, &routed_an, ReportRoot::Route, "routed and bundles > 0", "route.designation");
        assert!(!in_bundles.is_empty(), "{lang:?}");
        let items = found(&routed, &routed_an, ReportRoot::Bundle, "", "items");
        let contents = found(&routed, &routed_an, ReportRoot::Bundle, "", "count(contents)");
        assert_eq!(items, contents, "{lang:?}");
    }
    for (root, other) in [(ReportRoot::Route, "core"), (ReportRoot::Bundle, "designation"), (ReportRoot::FieldCable, "enclosures"), (ReportRoot::Bonding, "status")] {
        let kind = root.derived().unwrap();
        let with = |format: &str| check(&prj, &ReportDef { root: root.clone(), columns: vec![col("X", format, 1.0)], ..ReportDef::default() });
        for name in kind.names() {
            assert!(with(name).is_ok() && with(&format!("{}.{name}", kind.key())).is_ok(), "{root:?} {name}");
        }
        assert!(with(other).is_err() && with("net.name").is_err(), "{root:?}");
    }
}

/// A project whose tubing and PCT loops have values that a format could show in another way than they were typed.
fn typed_values() -> Project {
    use openecraft_core::process::PctLoop;
    let mut prj = openecraft_core::sample::example("pneumatic_press").unwrap();
    prj.fluid.allowance = 0.0;
    let values = [("8 mm", 1.005), ("DN25", 0.0), ("1.20 mm", 0.093_75), ("08", 12.3), ("1/4\"", 0.005), ("", 100.3)];
    for (i, w) in prj.pages.iter_mut().flat_map(|p| p.wires.iter_mut()).enumerate() {
        let (size, length) = values[i % values.len()];
        (w.cross_section, w.length) = (size.into(), length);
    }
    let one = |name: &str, range: &str, devices: &[&str]| PctLoop { name: name.into(), range: range.into(), devices: devices.iter().map(|d| (*d).into()).collect(), ..Default::default() };
    prj.pct_loops.extend([one("1.20", "4.20 mA", &["-B1", "-B10", "-B2"]), one("007", "1000", &["", "-B1"]), one("true", "", &[])]);
    prj
}

/// The demo with what the reports on terminal strips tell apart: spare terminals and jumpers on two levels.
fn strip_values() -> Project {
    let mut prj = demo_project();
    prj.info.name = "strips".into();
    prj.strips.entry("-X1".into()).or_default().spares = 2;
    openecraft_core::strips::set_jumper(&mut prj, "-X1", "1", 1);
    openecraft_core::strips::set_jumper(&mut prj, "-X1", "3", 2);
    prj
}

/// The demo with two safety functions, one met and one not, a subsystem of a device without data, and two standards
/// whose rules it violates.
fn safety_values() -> Project {
    use openecraft_core::model::safety::{Category, Pl, SafetyFunction, Subsystem};
    let mut prj = demo_project();
    prj.info.name = "safety".into();
    let tags = prj.all_tags();
    let sub = |name: &str, devices: &[&str], category: Category, dc: f32, mttfd: f32| Subsystem {
        name: name.into(),
        devices: devices.iter().map(|d| (*d).into()).collect(),
        category: Some(category),
        identical: true,
        dc,
        mttfd,
        ccf: true,
        ..Default::default()
    };
    prj.electrical.safety = vec![
        SafetyFunction { name: "SF1 Emergency stop".into(), required: Pl::C, subsystems: vec![sub("Input", &[&tags[0]], Category::Three, 90.0, 50.0), sub("Output", &[&tags[1]], Category::Three, 90.0, 40.0)], ..Default::default() },
        SafetyFunction { name: "SF2 Guard door".into(), required: Pl::E, subsystems: vec![sub("Input", &["-S99"], Category::B, 0.0, 0.0)], ..Default::default() },
    ];
    prj.electrical.standards.extend(["iec60204-1".to_string(), "ul508a".to_string()]);
    prj
}

#[test]
fn the_rows_of_the_safety_functions_and_the_rule_checks_filter_the_same_in_every_language() {
    use openecraft_i18n::{with_lang, Lang};
    let prj = safety_values();
    let an = Analysis::build(&prj);
    for lang in [Lang::En, Lang::De] {
        let found = |root: ReportRoot, filter: &str, format: &str| {
            let def = ReportDef { root, filter: filter.into(), columns: vec![col("X", format, 1.0)], ..ReportDef::default() };
            with_lang(lang, || run(&prj, &an, &def)).unwrap().rows.concat()
        };
        assert_eq!(found(ReportRoot::Safety, "kind = \"function\" and met", "safety.function"), ["SF1 Emergency stop"], "{lang:?}");
        assert_eq!(found(ReportRoot::Safety, "kind = \"function\" and met = false", "function"), ["SF2 Guard door"], "{lang:?}");
        assert_eq!(found(ReportRoot::Safety, "kind = \"subsystem\"", "subsystem"), ["Input", "Output", "Input"], "{lang:?}");
        let violated = found(ReportRoot::RuleCheck, "violations > 0 and checked >= violations", "rule_check.set");
        assert!(!violated.is_empty() && violated.iter().all(|s| !s.is_empty()), "{lang:?}: {violated:?}");
    }
    for root in [ReportRoot::Safety, ReportRoot::RuleCheck] {
        let kind = root.derived().unwrap();
        let with = |format: &str| check(&prj, &ReportDef { root: root.clone(), columns: vec![col("X", format, 1.0)], ..ReportDef::default() });
        for name in kind.names() {
            assert!(with(name).is_ok() && with(&format!("{}.{name}", kind.key())).is_ok(), "{root:?} {name}");
        }
        assert!(with("strip").is_err() && with("net.name").is_err(), "{root:?}");
    }
    for k in [ReportKind::SafetyFunctions, ReportKind::Verification] {
        let alone = run_alone(&prj, &shipped(k)).unwrap();
        assert_eq!(alone, table(&prj, &an, k), "{k:?} runs alone as with its analysis");
    }
}

#[test]
fn the_values_of_a_subsystem_filter_and_sort_as_numbers() {
    use openecraft_core::model::safety::{Category, SafetyFunction, Subsystem};
    use openecraft_core::model::{DeviceData, PartRef};
    let mut prj = demo_project();
    let mut subsystems = Vec::new();
    for (tag, data) in [("-K91", "PFHd: 1.2E-8"), ("-K92", "PFHd: 2.5E-9"), ("-K93", "MTTFd: 45")] {
        let number = format!("SAFE{tag}");
        prj.parts.push(openecraft_core::parts::Part { number: number.clone(), tech_data: data.into(), ..Default::default() });
        prj.devices.insert(tag.into(), DeviceData { parts: vec![PartRef { number, count: 1, ..Default::default() }], ..Default::default() });
        subsystems.push(Subsystem { name: tag.into(), devices: vec![tag.into()], category: Some(Category::Three), identical: true, dc: 90.0, ccf: true, ..Default::default() });
    }
    prj.electrical.safety = vec![SafetyFunction { name: "SF1".into(), subsystems, ..Default::default() }];
    let an = Analysis::build(&prj);
    let found = |filter: &str, sort: &str, format: &str| {
        let sorts = vec![ReportSort { format: sort.into(), descending: false }];
        let def = ReportDef { root: ReportRoot::Safety, filter: filter.into(), sorts, columns: vec![col("X", format, 1.0)], ..ReportDef::default() };
        run(&prj, &an, &def).unwrap().rows.concat()
    };
    // As texts, 1.20e-8 comes before 2.50e-9.
    assert_eq!(found("kind = \"subsystem\" and pfh > 0", "pfh", "pfh_text"), ["2.50e-9", "1.20e-8"]);
    assert_eq!(found("mttfd > 44 and mttfd < 46", "mttfd", "mttfd_text"), ["45.0"]);
    assert_eq!(found("dc >= 90", "subsystem", "dc"), ["90", "90", "90"]);
}

/// A motor on three phases and a heater on one, a power supply feeding a coil, a lamp without consumption data and
/// nothing else, and both rails of the mains in an assembly with every rating.
fn supply_values() -> Project {
    use openecraft_core::model::panel::{AssemblyRatings, Separation};
    use openecraft_core::parts::FnKind;
    let mut k = openecraft_core::testkit::Kit::new();
    let pots: Vec<u64> = ["L1", "L2", "L3"].iter().enumerate().map(|(i, l)| k.sym(&format!("pot_{}", l.to_lowercase()), 100.0 + 8.0 * i as f32, 20.0, "", l)).collect();
    let (q1, m1) = (k.sym("mps3", 100.0, 40.0, "-Q1", ""), k.sym("motor3", 100.0, 70.0, "-M1", ""));
    for (i, (a, b)) in [("1", "2"), ("3", "4"), ("5", "6")].iter().enumerate() {
        k.wire((pots[i], ""), (q1, a));
        k.wire((q1, b), (m1, ["U1", "V1", "W1"][i]));
    }
    let (f1, e1, n) = (k.sym("cb1", 200.0, 40.0, "-F1", ""), k.sym("heater", 200.0, 70.0, "-E1", ""), k.sym("pot_n", 200.0, 100.0, "", "N"));
    k.wire((pots[0], ""), (f1, "1"));
    k.wire((f1, "2"), (e1, "1"));
    k.wire((e1, "2"), (n, ""));
    let (t1, k1, p1) = (k.sym("psu", 260.0, 40.0, "-T1", ""), k.sym("coil", 260.0, 100.0, "-K1", ""), k.sym("lamp", 300.0, 80.0, "-P1", ""));
    k.wire((pots[0], ""), (t1, "L"));
    k.wire((t1, "L+"), (k1, "A1"));
    k.wire((t1, "L+"), (p1, "X1"));
    k.wire((k1, "A2"), (t1, "M"));
    k.wire((p1, "X2"), (t1, "M"));
    k.part("-Q1", FnKind::MotorProtection, "1 2 3 4 5 6", |p| p.current = "2.5 - 4 A".into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1 PE", |p| (p.current, p.power) = ("1.9 A".into(), "0.75 kW".into()));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
    k.part("-E1", FnKind::Heater, "1 2", |p| p.power = "1 kW".into());
    k.part("-T1", FnKind::PowerSupply, "L N PE L+ M", |p| (p.voltage, p.current) = ("230 V AC / 24 V DC".into(), "5 A".into()));
    k.part("-K1", FnKind::Coil, "A1 A2", |p| p.tech_data = "Coil power: 6 W".into());
    k.part("-P1", FnKind::Signal, "X1 X2", |_| {});
    let mut prj = k.prj;
    prj.info.name = "supply".into();
    let mut e = openecraft_core::model::panel::Enclosure { name: "+A1".into(), separation: Some(Separation::Form2b), ..Default::default() };
    e.items = ["-Q1", "-F1"].iter().enumerate().map(|(i, tag)| openecraft_core::model::panel::PanelItem { id: 9000 + i as u64, tag: (*tag).into(), ..Default::default() }).collect();
    e.ratings = AssemblyRatings { current: 125.0, diversity: 0.85, icw: 15.5, icw_time: 0.5, ipk: 30.0, icc: 50.0, icc_protection: 160.0, ip: " IP54 ".into() };
    prj.layout.enclosures = vec![e, openecraft_core::model::panel::Enclosure { name: "+A2".into(), ..Default::default() }].into();
    prj
}

/// [`supply_values`] with an inspection: a circuit that fails, one measured in part, a source as PELV, an own item, a
/// limit of its own and a fault current above the breaking capacity of a device.
fn inspection_values() -> Project {
    use openecraft_core::inspection::{set, set_header, set_source, Field, SourceField};
    let mut prj = supply_values();
    prj.info.name = "inspection".into();
    prj.parts.iter_mut().filter(|p| p.current == "16 A").for_each(|p| (p.type_number, p.tech_data) = ("B16".into(), "Breaking capacity: 6 kA".into()));
    for (circuit, field, value) in [
        ("-F1", Field::Continuity, "0.35"),
        ("-F1", Field::Insulation, "0.2"),
        ("-F1", Field::Polarity, "failed"),
        ("-F1", Field::Remark, "first line\nsecond line"),
        ("-Q1", Field::Insulation, "> 500"),
        ("-Q1", Field::PhaseSequence, "ok"),
    ] {
        assert!(set(&mut prj, circuit, field, value).unwrap(), "{circuit} {field:?}");
    }
    assert!(set_source(&mut prj, "-T1", SourceField::Measure, "pelv").unwrap());
    assert!(set_source(&mut prj, "-T1", SourceField::Insulation, "2.5").unwrap());
    for (key, value) in [("ik", "10"), ("limit.min_insulation", "2"), ("own.1.title", "Emergency lighting"), ("own.1", "ok"), ("check.fire", "failed"), ("inspector", "A. Tester")] {
        assert!(set_header(&mut prj, key, value).unwrap(), "{key}");
    }
    prj
}

#[test]
fn the_rows_of_the_loads_the_assemblies_and_the_inspection_filter_the_same_in_every_language() {
    use openecraft_i18n::{with_lang, Lang};
    let prj = inspection_values();
    let an = Analysis::build(&prj);
    for lang in [Lang::En, Lang::De] {
        let found = |root: ReportRoot, filter: &str, format: &str| {
            let def = ReportDef { root, filter: filter.into(), columns: vec![col("X", format, 1.0)], ..ReportDef::default() };
            with_lang(lang, || run(&prj, &an, &def)).unwrap().rows.concat()
        };
        assert_eq!(found(ReportRoot::Load, "kind = \"load\" and power = 1", "device"), ["-E1"], "{lang:?}");
        assert_eq!(found(ReportRoot::Load, "kind = \"feeder\" and rated = 16", "load.loads"), ["1"], "{lang:?}");
        assert_eq!(found(ReportRoot::Load, "kind = \"phase\"", "if(current > 0, 1, 0)"), ["1", "1", "1"], "{lang:?}");
        for kind in ["installed", "demand", "unbalance"] {
            assert_eq!(found(ReportRoot::Load, &format!("kind = \"{kind}\""), "kind"), [kind], "{lang:?}");
        }
        assert_eq!(found(ReportRoot::PowerSupplyLoad, "kind = \"load\" and current = 0.25", "device"), ["-K1"], "{lang:?}");
        assert_eq!(found(ReportRoot::PowerSupplyLoad, "kind = \"unknown\"", "device"), ["-P1"], "{lang:?}");
        assert_eq!(found(ReportRoot::PowerSupplyLoad, "kind = \"total\" and utilisation = 5", "rated"), ["5"], "{lang:?}");
        assert_eq!(found(ReportRoot::Assembly, "rated_current > 100 and icw = 15.5 and diversity < 0.9", "name"), ["+A1"], "{lang:?}");
        assert_eq!(found(ReportRoot::Assembly, "rated_current = \"\"", "assembly.name"), ["+A2"], "{lang:?}");
        assert_eq!(found(ReportRoot::InspectionCircuit, "verdict = \"failed\" and rated = 16 and continuity > 0.3", "circuit"), ["-F1"], "{lang:?}");
        assert_eq!(found(ReportRoot::InspectionCircuit, "verdict = \"incomplete\"", "circuit"), ["-Q1"], "{lang:?}");
        assert_eq!(found(ReportRoot::InspectionSource, "measure_code = \"pelv\" and voltage = 24 and insulation > 2", "source"), ["-T1"], "{lang:?}");
        assert_eq!(found(ReportRoot::InspectionItem, "kind = \"breaking\"", "value"), ["6 kA"], "{lang:?}");
        assert_eq!(found(ReportRoot::InspectionItem, "kind = \"limit\"", "value"), ["2"], "{lang:?}");
        for kind in ["supply", "insulation", "circuits", "result", "source"] {
            assert_eq!(found(ReportRoot::InspectionItem, &format!("kind = \"{kind}\""), "kind"), [kind], "{lang:?}");
        }
    }
}

#[test]
fn the_roots_of_the_loads_the_assemblies_and_the_inspection_check_names_and_run_alone() {
    let prj = inspection_values();
    let an = Analysis::build(&prj);
    for root in [ReportRoot::InspectionCircuit, ReportRoot::InspectionSource, ReportRoot::InspectionItem, ReportRoot::Load, ReportRoot::PowerSupplyLoad, ReportRoot::Assembly] {
        let kind = root.derived().unwrap();
        let with = |format: &str| check(&prj, &ReportDef { root: root.clone(), columns: vec![col("X", format, 1.0)], ..ReportDef::default() });
        for name in kind.names() {
            assert!(with(name).is_ok() && with(&format!("{}.{name}", kind.key())).is_ok(), "{root:?} {name}");
        }
        assert!(with("strip").is_err() && with("net.name").is_err(), "{root:?}");
    }
    let kinds = [ReportKind::Inspection, ReportKind::InspectionSummary, ReportKind::InspectionSources, ReportKind::LoadCalculation, ReportKind::PowerSupplyBudget, ReportKind::AssemblyRatings];
    for k in kinds {
        let alone = run_alone(&prj, &shipped(k)).unwrap();
        assert!(!alone.rows.is_empty(), "{k:?}");
        assert_eq!(alone, table(&prj, &an, k), "{k:?} runs alone as with its analysis");
    }
    for k in [ReportKind::BoardOverview, ReportKind::PvStrings, ReportKind::RackElevation] {
        assert!(shipped(k).is_step(), "{k:?} keeps its function");
    }
}

/// The times of the reports on the electrical calculations and the inspection against their functions, on a project
/// with 300 circuits, heaters, coils and power supplies. Median of three.
/// `cargo test -p openecraft-analysis --lib electrical_reports_against -- --ignored --nocapture`
#[test]
#[ignore = "timing, run by hand"]
fn time_the_electrical_reports_against_their_functions() {
    use openecraft_core::parts::FnKind;
    use std::time::Instant;
    let mut k = openecraft_core::testkit::Kit::new();
    k.prj = supply_values();
    let l1 = k.sym("pot_l1", 100.0, 520.0, "", "L1");
    let find = |k: &openecraft_core::testkit::Kit, tag: &str| k.prj.pages[0].symbols.iter().find(|s| s.tag == tag).unwrap().id;
    let t1 = find(&k, "-T1");
    for i in 0..300 {
        let (x, f, m, c) = (400.0 + 20.0 * i as f32, format!("-F{}", 100 + i), format!("-E{}", 100 + i), format!("-K{}", 100 + i));
        let (fs, ms, cs) = (k.sym("cb1", x, 40.0, &f, ""), k.sym("heater", x, 70.0, &m, ""), k.sym("coil", x, 110.0, &c, ""));
        k.wire((l1, ""), (fs, "1"));
        k.wire((fs, "2"), (ms, "1"));
        k.wire((t1, "L+"), (cs, "A1"));
        k.wire((cs, "A2"), (t1, "M"));
        k.part(&f, FnKind::Breaker1, "1 2", |p| (p.current, p.type_number) = ("16 A".into(), "B16".into()));
        k.part(&m, FnKind::Heater, "1 2", |p| p.power = "1 kW".into());
        k.part(&c, FnKind::Coil, "A1 A2", |p| p.tech_data = "Coil power: 6 W".into());
        let s = format!("-T{}", 100 + i);
        k.sym("psu", x, 150.0, &s, "");
        k.part(&s, FnKind::PowerSupply, "L N PE L+ M", |p| (p.voltage, p.current) = ("230 V AC / 24 V DC".into(), "5 A".into()));
    }
    let mut prj = k.prj;
    let a = prj.layout.enclosures[0].clone();
    prj.layout.enclosures.extend((0..100).map(|i| openecraft_core::model::panel::Enclosure { name: format!("+B{i}"), items: Vec::new(), ..a.clone() }));
    let an = Analysis::build(&prj);
    let ms = |f: &dyn Fn() -> Table| {
        let mut times: Vec<f64> = (0..3).map(|_| {
            let at = Instant::now();
            drop(f());
            at.elapsed().as_secs_f64() * 1000.0
        }).collect();
        times.sort_by(f64::total_cmp);
        times[1]
    };
    for k in [ReportKind::Inspection, ReportKind::InspectionSummary, ReportKind::InspectionSources, ReportKind::LoadCalculation, ReportKind::PowerSupplyBudget, ReportKind::AssemblyRatings] {
        let def = shipped(k);
        let (new, old) = (ms(&|| run(&prj, &an, &def).unwrap()), ms(&|| expected(&prj, &an, k)));
        println!("{k:?}: {} rows, definition {new:.2} ms, function {old:.2} ms, {:.2}x", expected(&prj, &an, k).rows.len(), new / old);
    }
}

#[test]
fn the_data_of_strips_and_their_elements_compares_as_numbers_and_is_the_same_in_every_language() {
    use openecraft_i18n::{with_lang, Lang};
    let prj = strip_values();
    let an = Analysis::build(&prj);
    for lang in [Lang::En, Lang::De] {
        let found = |root: ReportRoot, filter: &str, format: &str| {
            let def = ReportDef { root, filter: filter.into(), columns: vec![col("X", format, 1.0)], ..ReportDef::default() };
            with_lang(lang, || run(&prj, &an, &def)).unwrap().rows.concat()
        };
        assert_eq!(found(ReportRoot::TerminalStrip, "spares = 2 and terminals > 3 and length > 1 mm", "terminal_strip.strip"), ["-X1"], "{lang:?}");
        assert_eq!(found(ReportRoot::StripElement, "kind = \"spare\"", "strip_element.strip"), ["-X1", "-X1"], "{lang:?}");
        assert_eq!(found(ReportRoot::StripElement, "jumper = 2", "designation"), ["3"], "{lang:?}");
        assert_eq!(found(ReportRoot::StripElement, "strip = \"-X1\" and start = 0 mm", "number"), ["1"], "{lang:?}");
    }
    for root in [ReportRoot::TerminalStrip, ReportRoot::StripElement] {
        let kind = root.derived().unwrap();
        let with = |format: &str| check(&prj, &ReportDef { root: root.clone(), columns: vec![col("X", format, 1.0)], ..ReportDef::default() });
        for name in kind.names() {
            assert!(with(name).is_ok() && with(&format!("{}.{name}", kind.key())).is_ok(), "{root:?} {name}");
        }
        assert!(with("side").is_err() && with("net.name").is_err(), "{root:?}");
    }
    let alone = run_alone(&prj, &shipped(ReportKind::TerminalStripOverview)).unwrap();
    assert_eq!(alone, table(&prj, &an, ReportKind::TerminalStripOverview), "the strips run alone as with their analysis");
}

/// The guard of the shipped definitions, which run instead of their report functions: each is named
/// as its report, gives the table of that function on the demo, every example, [`typed_values`], [`connection_values`],
/// [`strip_values`], [`safety_values`], [`supply_values`] and [`inspection_values`] in
/// English and in German, has rows on some project and declares its reads in the built-in reports.
#[test]
fn every_shipped_definition_gives_the_table_of_its_function_and_declares_its_reads() {
    use openecraft_i18n::{with_lang, Lang};
    let projects: Vec<(Project, Analysis)> = [demo_project(), typed_values(), connection_values(), strip_values(), safety_values(), supply_values(), inspection_values()].into_iter().chain(EXAMPLES.iter().map(|e| (e.build)())).map(|p| {
        let an = Analysis::build(&p);
        (p, an)
    }).collect();
    let builtin = crate::reports::builtin();
    let mut shipped_kinds = 0;
    for k in ReportKind::ALL {
        let def = shipped(k);
        if def.is_step() {
            continue;
        }
        shipped_kinds += 1;
        assert_eq!(def.name, k.name());
        let mut rows = 0;
        for lang in [Lang::En, Lang::De] {
            with_lang(lang, || {
                for (prj, an) in &projects {
                    let t = run(prj, an, &def).unwrap_or_else(|e| panic!("{}: {e}", k.name()));
                    assert_eq!(t, expected(prj, an, k), "{} in {}, {lang:?}", k.name(), prj.info.name);
                    assert_eq!(table(prj, an, k), t, "{}", k.name());
                    rows += t.rows.len();
                }
            });
        }
        assert!(rows > 0, "{}: some project has rows", k.name());
        let r = builtin.iter().find(|r| r.name == k.name()).unwrap();
        assert!(r.reads.is_some() && r.key.is_some(), "{}", k.name());
        assert_eq!(r.areas, areas(&def), "{}", k.name());
    }
    assert!(shipped_kinds >= 19);
}

/// The other built-in reports: their definition is only a code step, whose table is that of the report function with
/// every flag, on the project and through a reader of the areas it declares.
#[test]
fn every_report_of_a_code_step_gives_the_table_of_its_function_and_reads_only_what_the_step_does() {
    use openecraft_i18n::{with_lang, Lang};
    let values = [demo_project(), typed_values(), connection_values(), strip_values(), safety_values(), supply_values(), inspection_values(), field_plant(), bars_and_bus()];
    let projects: Vec<(Project, Analysis)> = values.into_iter().chain(EXAMPLES.iter().map(|e| (e.build)())).map(|p| {
        let an = Analysis::build(&p);
        (p, an)
    }).collect();
    let builtin = crate::reports::builtin();
    let kinds: Vec<ReportKind> = ReportKind::ALL.into_iter().filter(|k| shipped(*k).is_step()).collect();
    assert_eq!(kinds.len(), crate::reports::steps().len());
    let mut without_rows = Vec::new();
    for k in kinds {
        let (def, r) = (shipped(k), builtin.iter().find(|r| r.name == k.name()).unwrap());
        assert_eq!((def.name.as_str(), def.code.as_str()), (k.name(), k.name()));
        assert!(check(&projects[0].0, &def).is_ok() && areas(&def).is_empty());
        let step = &crate::reports::steps()[k.name()];
        assert_eq!(step.reads.as_ref().map(|s| s.areas.clone()).unwrap_or_default(), r.areas, "{k:?}: the areas of its step and no others");
        assert_eq!(r.reads.is_some(), r.key.is_some(), "{k:?}");
        let mut rows = 0;
        for lang in [Lang::En, Lang::De] {
            with_lang(lang, || {
                for (prj, an) in &projects {
                    let old = crate::reports::step_table(prj, an, k);
                    assert_eq!(table(prj, an, k), old, "{k:?} in {}, {lang:?}", prj.info.name);
                    if let Some(reads) = &r.reads {
                        assert_eq!(reads(&Reader::plain(prj, an)).unwrap(), old, "{k:?} read in {}, {lang:?}", prj.info.name);
                    }
                    rows += old.rows.len();
                }
            });
        }
        if rows == 0 {
            without_rows.push(k);
        }
    }
    assert_eq!(without_rows, [ReportKind::InstallationCircuits, ReportKind::OptionsOverview], "the others have rows on some project");
}

/// The demo with a copper bar, two KNX devices, an assembly and a placed macro, which no example has.
fn bars_and_bus() -> Project {
    use openecraft_core::model::{DeviceData, PartRef};
    let mut prj = demo_project();
    prj.layout.manufacturing.bars.push(openecraft_core::manufacturing::CopperBar { name: "L1".into(), enclosure: "+CAB1".into(), width: 20.0, thickness: 5.0, count: 1, segments: vec![300.0], ..Default::default() });
    for (tag, number, address) in [("-T91", "GEN.KNX-PS-320", "1.1"), ("-K91", "GEN.KNX-SA-24-16A", "1.1.1")] {
        prj.parts.push(openecraft_core::parts::default_catalog().into_iter().find(|p| p.number == number).unwrap());
        prj.devices.insert(tag.into(), DeviceData { parts: vec![PartRef { number: number.into(), count: 1, ..Default::default() }], ..Default::default() });
        openecraft_core::properties::set(&mut prj, &Object::Device(tag.to_string()), openecraft_core::knx::ADDRESS, address).unwrap();
    }
    let components = vec![openecraft_core::parts::Component { number: "GEN.KNX-PS-320".into(), quantity: 2.0 }];
    prj.parts.push(openecraft_core::parts::Part { number: "SET".into(), description: "Two in a set".into(), components, ..Default::default() });
    prj.devices.get_mut("-M1").unwrap().parts.push(PartRef { number: "SET".into(), count: 1, ..Default::default() });
    let page = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let items = vec![prj.pages[page].symbols[0].id];
    prj.component_classes.push(openecraft_core::macros::Macro { name: "Pump".into(), description: "Pump drive".into(), ..Default::default() }.into());
    prj.pages[page].macro_boxes.push(openecraft_core::model::macro_box::MacroBox { id: 900_001, name: "Pump".into(), values: [("KW".to_string(), "1.5".to_string())].into(), items, ..Default::default() });
    prj
}

#[test]
fn a_definition_of_the_project_that_is_only_a_step_lists_no_objects_and_reads_what_the_step_does() {
    let mut prj = demo_project();
    let only = ReportDef { name: "strings".into(), root: ReportRoot::Net, code: "pv_strings".into(), ..ReportDef::default() };
    assert!(only.is_step());
    let listing = ReportDef { name: "nets".into(), columns: vec![col("Name", "name", 1.0)], ..only.clone() };
    for def in [&listing, &ReportDef { filter: "true".into(), ..only.clone() }, &ReportDef { total: true, ..only.clone() }, &ReportDef { code: String::new(), ..only.clone() }] {
        assert!(!def.is_step(), "{def:?}");
    }
    assert_eq!(run_alone(&prj, &only).unwrap(), Table::default());
    prj.forms.report_defs = vec![only, listing];
    let found = reports(&prj, crate::reports::steps());
    assert_eq!(found[0].areas, [Area::Layout, Area::Parts], "no page, no net");
    assert!([Area::Pages, Area::Netlist, Area::Layout].iter().all(|a| found[1].areas.contains(a)));
    let an = Analysis::build(&prj);
    assert_eq!((found[0].run)(&prj, &an).unwrap(), table(&prj, &an, ReportKind::PvStrings));
}

#[test]
fn a_plc_root_runs_alone_as_with_its_analysis_and_refuses_unknown_names() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let def = ReportDef { columns: vec![col("Address", "plc.address", 1.0), col("Symbolic", "symbolic", 1.0)], ..shipped(ReportKind::PlcAssignment) };
    let alone = run_alone(&prj, &def).unwrap();
    assert!(!alone.rows.is_empty(), "the demo has PLC channels");
    assert_eq!(alone.rows, run(&prj, &an, &def).unwrap().rows);
    assert_eq!(alone.targets, expected(&prj, &an, ReportKind::PlcAssignment).targets, "a row leads to its symbol");
    let rows = DerivedRows::of(&prj, &an, &ReportRoot::PlcChannel).unwrap();
    let channel = Object::Derived(DerivedKind::PlcChannel, 0);
    let read = |obj: &Object, text: &str| evaluate_text_in(&prj, Some(&rows), obj, text).unwrap().value;
    assert_eq!(read(&channel, "plc.address"), read(&channel, "address"));
    assert!(matches!(read(&channel, "nonsense"), Value::Error(_)), "an unknown name is refused");
    assert!(matches!(read(&channel, "net.address"), Value::Error(_)), "a channel is no net");
    assert!(matches!(read(&Object::Derived(DerivedKind::Net, 0), "address"), Value::Error(_)), "a net is no channel");
    let with = |root: ReportRoot, format: &str| check(&prj, &ReportDef { root, columns: vec![col("X", format, 1.0)], ..def.clone() });
    for name in DerivedKind::PlcChannel.names() {
        assert!(with(ReportRoot::PlcChannel, name).is_ok() && with(ReportRoot::PlcChannel, &format!("plc.{name}")).is_ok(), "{name}");
    }
    for text in ["nonsense", "net.address", "voltage", "device.tag"] {
        assert!(with(ReportRoot::PlcChannel, text).is_err(), "{text}");
    }
    assert!(with(ReportRoot::Net, "address").is_err() && with(ReportRoot::Device, "plc.address").is_err());
}

/// #2763: the list did not show the symbolic address.
#[test]
fn the_plc_assignment_shows_the_symbolic_addresses_when_there_are_some() {
    let mut prj = demo_project();
    let k = ReportKind::PlcAssignment;
    let shown = |prj: &Project| {
        let an = Analysis::build(prj);
        let t = table(prj, &an, k);
        assert_eq!(t, expected(prj, &an, k));
        t
    };
    let before = shown(&prj);
    assert!(!before.headers.iter().any(|h| h == "Symbolic address"), "a column without a value is left out");
    let (_, id) = before.targets[1].expect("the demo has PLC channels");
    prj.put_function_value(id, "plc.symbolic", "Start");
    let t = shown(&prj);
    assert_eq!(t.headers.last().unwrap(), "Symbolic address");
    let cells: Vec<&str> = t.rows.iter().map(|r| r.last().unwrap().as_str()).collect();
    assert_eq!((cells[1], cells.iter().filter(|c| !c.is_empty()).count()), ("Start", 1));
}

#[test]
fn a_plc_channel_names_its_controller_and_its_numbers_filter_and_sort_as_numbers() {
    use openecraft_core::model::PlcCard;
    use openecraft_core::plc_hw::{Station, StationKind};
    assert_eq!((number_value("4"), number_value("04"), number_value("X2"), number_value("")), (Value::Num(4.0), Value::Text("04".into()), Value::Text("X2".into()), Value::Empty));
    assert_eq!(address_numbers("%IX10.7"), (Value::Num(10.0), Value::Num(7.0)));
    assert_eq!(address_numbers("IW64"), (Value::Num(64.0), Value::Empty));
    assert_eq!((address_numbers("U1"), address_numbers("")), ((Value::Empty, Value::Empty), (Value::Empty, Value::Empty)));
    let mut prj = demo_project();
    let cards = openecraft_core::plc::cards(&prj);
    let [a, b] = [cards[0].clone(), cards[1].clone()];
    let own = |name: &str| Station { name: name.into(), ..Default::default() };
    prj.plc.stations = vec![own("CPU 1"), own("CPU 2"), Station { name: "ET 1".into(), kind: StationKind::IoDevice, controller_name: "CPU 2".into(), ..Default::default() }];
    prj.plc_cards.insert(a.clone(), PlcCard { station_name: "CPU 1".into(), rack_number: "0".into(), slot: "4".into(), ..Default::default() });
    prj.plc_cards.insert(b.clone(), PlcCard { station_name: "ET 1".into(), slot: "X2".into(), ..Default::default() });
    prj.upgrade_plc_ids();
    // The second card has the addresses 10.0, 9.0 and so on.
    let mut byte = 10;
    for s in prj.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).filter(|s| s.tag == b) {
        s.label = format!("I{byte}.0");
        byte -= 1;
    }
    assert!(byte < 9, "the second card has several points");
    let an = Analysis::build(&prj);
    let cell = |filter: &str, formats: [&str; 4]| {
        let def = ReportDef { filter: filter.into(), columns: formats.map(|f| col("X", f, 1.0)).to_vec(), sorts: vec![ReportSort { format: "byte".into(), descending: true }], ..shipped(ReportKind::PlcAssignment) };
        run(&prj, &an, &def).unwrap().rows
    };
    let second = cell("controller = \"CPU 2\"", ["card", "station", "slot", "address"]);
    assert_eq!(second.len(), 10 - byte, "{second:?}");
    assert_eq!(second[0], [b.as_str(), "ET 1", "X2", "I10.0"]);
    assert_eq!(second[1][3], "I9.0", "by number");
    assert_eq!(cell("byte >= 10", ["card", "byte", "bit", "data_type"]), [[b.as_str(), "10", "0", "Bool"]]);
    let first = cell("rack = 0 and slot = 4", ["card", "station", "controller", "rack"]);
    assert!(!first.is_empty() && first.iter().all(|r| *r == [a.as_str(), "CPU 1", "CPU 1", "0"]), "{first:?}");
}

#[test]
fn an_unconnected_plc_channel_is_a_row_and_one_on_a_page_outside_the_analysis_is_none() {
    use openecraft_core::model::page_types::PageType;
    let mut prj = demo_project();
    let (page, id) = run_alone(&prj, &shipped(ReportKind::PlcAssignment)).unwrap().targets[0].expect("the demo has PLC channels");
    let mut copy = prj.pages[page].symbols.iter().find(|s| s.id == id).unwrap().clone();
    copy.id = prj.new_id();
    copy.label = "I77.0".into();
    let mut spare = prj.pages[page].clone();
    (spare.id, spare.name) = (prj.new_id(), "spare".into());
    (spare.symbols, spare.wires) = (vec![copy], Vec::new());
    prj.pages.push(spare);
    let unused = ReportDef { filter: "connected = \"\" and address = \"I77.0\"".into(), ..shipped(ReportKind::PlcAssignment) };
    let rows = |prj: &Project| {
        let an = Analysis::build(prj);
        assert_eq!(table(prj, &an, ReportKind::PlcAssignment), expected(prj, &an, ReportKind::PlcAssignment));
        run(prj, &an, &unused).unwrap().rows.len()
    };
    assert_eq!(rows(&prj), 1, "a channel without a connection");
    prj.page_types.push(PageType { key: "draft".into(), base: "schematic".into(), ..Default::default() });
    prj.pages.last_mut().unwrap().type_key = "draft".into();
    assert_eq!(rows(&prj), 0, "its page is not analysed");
}

/// The hose list as a definition over the hoses of the analysis, without its total.
fn hose_list() -> ReportDef {
    ReportDef {
        name: "hose_list".into(),
        root: ReportRoot::Hose,
        columns: vec![
            col("Hose no.", "number", 0.7),
            col("From", "from", 1.4),
            col("To", "to", 1.4),
            col("Medium", "medium", 1.1),
            col("Nominal size", "size", 0.8),
            col("Colour", "color", 0.6),
            // As the list rounds it: a format rounds a tie (7.895) the other way.
            col("Length (m)", "length_text", 0.7),
            col("Page", "page", 0.6),
        ],
        ..ReportDef::default()
    }
}

/// The hose list without its total row (`Total` in the colour column, the sum in the length
/// column), which a definition writes in its own way: as the sum of its length column.
fn without_total(mut t: Table) -> Table {
    if t.targets.last() == Some(&None) {
        t.rows.pop();
        t.targets.pop();
    }
    t
}

#[test]
fn the_hose_list_runs_from_a_definition_equal_to_its_function() {
    // A length on a rounding tie (7.895 m): the format rounds the decimal, the function the stored binary number.
    let tie = |a: &str, b: &str| matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(a), Ok(b)) if (a - b).abs() < 0.0101);
    let rows = assert_same_by(&hose_list(), ReportKind::HoseList, without_total, |column, a, b| a == b || column == 6 && tie(a, b));
    assert!(rows > 0, "some project has a hose");
}

#[test]
fn the_total_of_a_hose_definition_is_the_total_of_the_hose_list() {
    let def = ReportDef { columns: vec![ReportColumn { aggregate: Some(Aggregate::Sum), ..col("Length (m)", "length", 1.0) }], total: true, ..hose_list() };
    let mut totals = 0;
    for prj in std::iter::once(demo_project()).chain(EXAMPLES.iter().map(|e| (e.build)())) {
        let an = Analysis::build(&prj);
        let old = table(&prj, &an, ReportKind::HoseList);
        let Some(last) = old.rows.last().filter(|_| old.targets.last() == Some(&None)) else { continue };
        let new = run(&prj, &an, &def).unwrap();
        let sum: f64 = new.rows.last().unwrap()[0].strip_suffix(" m").expect("a length in metres").parse().unwrap();
        assert!((sum - last[6].parse::<f64>().unwrap()).abs() < 0.006, "{sum} against {}", last[6]);
        totals += 1;
    }
    assert!(totals > 0, "some project has hoses with lengths");
}

#[test]
fn a_tubing_length_on_a_rounding_tie_shows_as_its_function_shows_it() {
    let mut prj = EXAMPLES.iter().map(|e| (e.build)()).find(|p| !openecraft_core::fluid::hoses(p, &Analysis::build(p).open).is_empty()).expect("an example with hoses");
    prj.fluid.allowance = 0.0;
    // 3/32 m, exact in binary: the twelve hoses of a row give 1.125 m.
    for w in prj.pages.iter_mut().flat_map(|p| p.wires.iter_mut()) {
        w.length = 0.093_75;
    }
    let an = Analysis::build(&prj);
    let def = shipped(ReportKind::TubingList);
    let new = run(&prj, &an, &def).unwrap();
    let mut shown: Vec<String> = new.rows.iter().map(|r| r[5].clone()).collect();
    let mut function: Vec<String> = openecraft_core::fluid::tubing(&prj, &an.routing.hoses(&prj, &an.open)).iter().map(|m| openecraft_core::fluid::length_text(m.length)).collect();
    shown.sort();
    function.sort();
    assert_eq!(shown, function);
    let rounded = run(&prj, &an, &ReportDef { columns: vec![col("Total length (m)", "if(length, format(value_of(length), \"0.00\"), \"–\")", 0.8)], ..def }).unwrap();
    assert!(new.rows.iter().zip(&rounded.rows).any(|(a, b)| a[5] != b[0]), "some row is on a tie, which the format rounds the other way: {:?}", new.rows);
}

#[test]
fn a_hose_root_runs_alone_as_with_its_analysis_and_refuses_unknown_names() {
    let prj = EXAMPLES.iter().map(|e| (e.build)()).find(|p| !openecraft_core::fluid::hoses(p, &Analysis::build(p).open).is_empty()).expect("an example with hoses");
    let an = Analysis::build(&prj);
    let def = ReportDef { columns: vec![col("Hose", "hose.number", 1.0), col("Page", "page", 1.0)], ..hose_list() };
    let alone = run_alone(&prj, &def).unwrap();
    assert!(!alone.rows.is_empty());
    assert_eq!(alone.rows, run(&prj, &an, &def).unwrap().rows);
    assert_eq!(alone.targets, without_total(table(&prj, &an, ReportKind::HoseList)).targets, "a row leads to the symbol at its first end");
    let rows = DerivedRows::of(&prj, &an, &ReportRoot::Hose).unwrap();
    let hose = Object::Derived(DerivedKind::Hose, 0);
    let read = |obj: &Object, text: &str| evaluate_text_in(&prj, Some(&rows), obj, text).unwrap().value;
    assert_eq!(read(&hose, "hose.number"), read(&hose, "number"));
    assert!(!read(&hose, "page").text().is_empty(), "page is the hose's, not a page's");
    assert!(["quantity", "empty"].contains(&read(&hose, "length").kind()));
    assert!(matches!(read(&hose, "nonsense"), Value::Error(_)), "an unknown name is refused");
    assert!(matches!(read(&hose, "plc.number"), Value::Error(_)), "a hose is no channel");
    assert!(matches!(read(&Object::Derived(DerivedKind::Tubing, 0), "number"), Value::Error(_)), "a tubing row is no hose");
    let tubing = DerivedRows::of(&prj, &an, &ReportRoot::Tubing).unwrap();
    let row = Object::Derived(DerivedKind::Tubing, 0);
    let pieces = evaluate_text_in(&prj, Some(&tubing), &row, "tubing.pieces").unwrap().value;
    assert!(pieces.num().unwrap() >= 1.0, "{pieces:?}");
    let with = |root: ReportRoot, format: &str| check(&prj, &ReportDef { root, columns: vec![col("X", format, 1.0)], ..def.clone() });
    for root in [ReportRoot::Hose, ReportRoot::Tubing] {
        let kind = root.derived().unwrap();
        for name in kind.names() {
            assert!(with(root.clone(), name).is_ok() && with(root.clone(), &format!("{}.{name}", kind.key())).is_ok(), "{root:?} {name}");
        }
        assert!(with(root.clone(), "nonsense").is_err() && with(root, "plc.number").is_err());
    }
    assert!(with(ReportRoot::Tubing, "number").is_err() && with(ReportRoot::Device, "hose.number").is_err());
}

#[test]
fn the_data_of_a_hose_compares_as_quantities_and_the_same_in_every_language() {
    use openecraft_core::fluid::{HoseConfig, LineType, Medium};
    use openecraft_i18n::{with_lang, Lang};
    assert_eq!(measured(100.3, UnitGroup::Length, "m").text(), "100.3 m");
    assert_eq!((measured(0.0, UnitGroup::Length, "m"), measured(10.5, UnitGroup::Pressure, "bar").text()), (Value::Empty, "10.5 bar".to_string()));
    let mut prj = openecraft_core::sample::example("pneumatic_press").unwrap();
    prj.fluid.allowance = 100.0;
    let an = Analysis::build(&prj);
    let wires = an.open.nets.iter().find(|n| n.fluid && !n.mixed && n.pins.len() > 1 && !n.wires.is_empty()).expect("a hose").wires.clone();
    let config = HoseConfig { line: LineType::Pipe, part: "P-8".into(), fitting_a: "FA".into(), fitting_b: "FB".into(), pressure: 10.5, ..Default::default() };
    for (page, id) in wires {
        let wire = prj.pages[page].wires.iter_mut().find(|w| w.id == id).unwrap();
        (wire.medium, wire.length, wire.cross_section, wire.hose) = (Some(Medium::Vacuum), 100.3, "8 mm".into(), Some(config.clone()));
    }
    let an = Analysis::build(&prj);
    let names = ["length", "cut_length", "size", "kind", "part", "fitting_from", "fitting_to", "pressure", "routed"];
    let hose = ReportDef {
        root: ReportRoot::Hose,
        filter: "medium_code = \"vacuum\" and kind = \"pipe\" and length > 100 m and pressure >= 10 bar and size = 8 mm".into(),
        columns: names.map(|n| col("X", n, 1.0)).to_vec(),
        ..ReportDef::default()
    };
    let tubing = ReportDef { root: ReportRoot::Tubing, filter: "medium_code = \"vacuum\" and kind = \"pipe\" and length > 100 m".into(), columns: vec![col("X", "part", 1.0)], ..ReportDef::default() };
    for lang in [Lang::En, Lang::De] {
        let (hoses, rows) = with_lang(lang, || (run(&prj, &an, &hose).unwrap().rows, run(&prj, &an, &tubing).unwrap().rows));
        assert!(!hoses.is_empty(), "{lang:?}");
        assert!(hoses.iter().all(|r| *r == ["100.3 m", "100.5 m", "8 mm", "pipe", "P-8", "FA", "FB", "10.5 bar", "false"]), "{lang:?} {hoses:?}");
        assert_eq!(rows, [["P-8"]], "{lang:?}");
    }
}

#[test]
fn a_loop_root_runs_alone_as_with_its_analysis_and_refuses_unknown_names() {
    let prj = openecraft_core::sample::example("building_services").unwrap();
    let an = Analysis::build(&prj);
    let def = ReportDef { columns: vec![col("Loop", "loop.name", 1.0), col("Status", "status", 1.0)], ..shipped(ReportKind::PctLoops) };
    let alone = run_alone(&prj, &def).unwrap();
    assert!(!alone.rows.is_empty());
    assert_eq!(alone.rows, run(&prj, &an, &def).unwrap().rows);
    assert_eq!(alone.targets, expected(&prj, &an, ReportKind::PctLoops).targets, "a row leads to the first instrument of its loop");
    assert!(alone.targets.iter().any(Option::is_some));
    let rows = DerivedRows::of(&prj, &an, &ReportRoot::PctLoop).unwrap();
    let lp = Object::Derived(DerivedKind::Loop, 0);
    let read = |obj: &Object, text: &str| evaluate_text_in(&prj, Some(&rows), obj, text).unwrap().value;
    assert_eq!(read(&lp, "loop.name"), read(&lp, "name"));
    assert!(!read(&lp, "status").text().is_empty());
    assert!(matches!(read(&lp, "nonsense"), Value::Error(_)), "an unknown name is refused");
    assert!(matches!(read(&lp, "plc.number"), Value::Error(_)), "a loop is no channel");
    assert!(matches!(read(&lp, "hose.number"), Value::Error(_)), "a loop is no hose");
    assert!(matches!(read(&Object::Derived(DerivedKind::Hose, 0), "name"), Value::Error(_)), "a hose is no loop");
    let with = |root: ReportRoot, format: &str| check(&prj, &ReportDef { root, columns: vec![col("X", format, 1.0)], ..def.clone() });
    for name in DerivedKind::Loop.names() {
        assert!(with(ReportRoot::PctLoop, name).is_ok() && with(ReportRoot::PctLoop, &format!("loop.{name}")).is_ok(), "{name}");
    }
    assert!(with(ReportRoot::PctLoop, "nonsense").is_err() && with(ReportRoot::PctLoop, "hose.number").is_err());
    assert!(with(ReportRoot::Hose, "status").is_err() && with(ReportRoot::Device, "loop.name").is_err());
}

#[test]
fn a_loop_is_found_by_its_status_and_its_devices_in_every_language() {
    use openecraft_core::process::PctLoop;
    use openecraft_i18n::{with_lang, Lang};
    let mut prj = openecraft_core::sample::example("building_services").unwrap();
    prj.pct_loops.push(PctLoop { name: "900".into(), range: "0 … 10 bar".into(), devices: vec!["-NIX1".into(), "-NIX10".into()], ..Default::default() });
    prj.pct_loops.push(PctLoop { name: "901".into(), devices: vec!["-NIX10".into()], ..Default::default() });
    prj.pct_loops.push(PctLoop { name: "902".into(), ..Default::default() });
    let an = Analysis::build(&prj);
    for lang in [Lang::En, Lang::De] {
        let found = |filter: &str, formats: [&str; 3]| {
            let def = ReportDef { filter: filter.into(), columns: formats.map(|f| col("X", f, 1.0)).to_vec(), ..shipped(ReportKind::PctLoops) };
            with_lang(lang, || run(&prj, &an, &def)).unwrap()
        };
        let one = found("\"-NIX1\" in devices and status_code = \"planned\"", ["name", "devices", "missing"]);
        assert_eq!((one.rows, one.targets), (vec![vec!["900".to_string(), "-NIX1, -NIX10".into(), "-NIX1, -NIX10".into()]], vec![None]), "{lang:?}");
        let bare = found("name = \"902\" and devices = \"\" and defined", ["status_code", "variable_code", "missing"]);
        assert_eq!(bare.rows, [["planned", "", ""]], "a loop without instruments and devices, {lang:?}");
        for filter in ["variable_code = \"T\"", "\"TIC\" in functions"] {
            let t = found(filter, ["name", "functions", "variable"]);
            assert!(!t.rows.is_empty() && t.targets.iter().all(Option::is_some), "{filter} {lang:?}");
        }
    }
    let every = ReportDef {
        filter: "\"-NIX10\" in devices".into(),
        groups: vec!["status_code".into()],
        columns: vec![ReportColumn { aggregate: Some(Aggregate::List), ..col("X", "devices", 1.0) }],
        ..shipped(ReportKind::PctLoops)
    };
    assert_eq!(run(&prj, &an, &every).unwrap().rows, [["-NIX1, -NIX10"]], "each device once");
}

/// The marking report as a definition over the markers of the analysis.
fn marking_list() -> ReportDef {
    ReportDef {
        name: "marking_list".into(),
        root: ReportRoot::Marker,
        columns: vec![
            col("Material", "material", 1.2),
            col("Category", "category", 1.0),
            col("Text", "text", 1.6),
            col("Count", "count", 0.5),
            col("Enclosure", "enclosure", 0.8),
            col("Belongs to", "group", 1.6),
        ],
        ..ReportDef::default()
    }
}

#[test]
fn the_marking_report_runs_from_a_definition_equal_to_its_function() {
    assert!(assert_same(&marking_list(), ReportKind::Marking) > 0, "some project has markers");
}

#[test]
fn a_marker_root_runs_alone_as_with_its_analysis_and_refuses_unknown_names() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let def = ReportDef { columns: vec![col("Text", "marker.text", 1.0), col("Count", "count", 0.5)], ..marking_list() };
    let alone = run_alone(&prj, &def).unwrap();
    assert!(!alone.rows.is_empty());
    assert_eq!(alone.rows, run(&prj, &an, &def).unwrap().rows);
    assert_eq!(alone.targets, table(&prj, &an, ReportKind::Marking).targets, "a marker leads nowhere, as in the marking report");
    let rows = DerivedRows::of(&prj, &an, &ReportRoot::Marker).unwrap();
    let m = Object::Derived(DerivedKind::Marker, 0);
    let read = |obj: &Object, text: &str| evaluate_text_in(&prj, Some(&rows), obj, text).unwrap().value;
    assert_eq!(read(&m, "marker.text"), read(&m, "text"));
    assert!(matches!(read(&m, "count"), Value::Num(n) if n >= 1.0), "a count is a number");
    assert!(matches!(read(&m, "nonsense"), Value::Error(_)), "an unknown name is refused");
    assert!(matches!(read(&m, "loop.name"), Value::Error(_)), "a marker is no loop");
    assert!(matches!(read(&Object::Derived(DerivedKind::Loop, 0), "text"), Value::Error(_)), "a loop is no marker");
    let total = ReportDef { groups: vec!["material".into()], columns: vec![col("Material", "material", 1.0), ReportColumn { aggregate: Some(Aggregate::Sum), ..col("Count", "count", 0.5) }], ..def.clone() };
    let pieces = run(&prj, &an, &total).unwrap();
    let material = openecraft_core::marking::material(&openecraft_core::marking::markers(&prj, &an.index, &an.connections));
    assert_eq!(pieces.rows.iter().filter(|r| !r[0].is_empty()).map(|r| (r[0].clone(), r[1].clone())).collect::<Vec<_>>(), material.iter().map(|(p, n)| (p.clone(), n.to_string())).collect::<Vec<_>>(), "the sum of count is the marker material");
    let with = |root: ReportRoot, format: &str| check(&prj, &ReportDef { root, columns: vec![col("X", format, 1.0)], ..def.clone() });
    for name in DerivedKind::Marker.names() {
        assert!(with(ReportRoot::Marker, name).is_ok() && with(ReportRoot::Marker, &format!("marker.{name}")).is_ok(), "{name}");
    }
    assert!(with(ReportRoot::Marker, "nonsense").is_err() && with(ReportRoot::Marker, "loop.name").is_err());
    assert!(with(ReportRoot::PctLoop, "text").is_err() && with(ReportRoot::Device, "marker.text").is_err());
}

#[test]
fn wire_markers_are_found_in_every_language_with_their_text_as_printed_and_a_row_per_end() {
    use openecraft_core::marking::WireText;
    use openecraft_i18n::{with_lang, Lang};
    let mut prj = demo_project();
    let mut an = Analysis::build(&prj);
    let mut wires = 0;
    for c in Arc::make_mut(&mut an.connections).iter_mut().filter(|c| c.cable.is_empty()) {
        c.number = if wires == 0 { "01".into() } else { String::new() };
        wires += 1;
    }
    assert!(wires > 1);
    let def = ReportDef {
        filter: "category_code = \"wire\"".into(),
        columns: vec![col("Text", "text", 1.0), col("Count", "count", 1.0), col("Group", "group", 1.0)],
        ..marking_list()
    };
    for lang in [Lang::En, Lang::De] {
        let numbers = with_lang(lang, || run(&prj, &an, &def)).unwrap();
        assert_eq!(numbers.rows, [["01", "2", "01"]], "a label per end, none for a wire without a number, {lang:?}");
    }
    let one = ReportDef { filter: "category_code = \"wire\" and text = \"1\"".into(), ..def.clone() };
    assert!(run(&prj, &an, &one).unwrap().rows.is_empty(), "01 is not 1");
    prj.marking.wire_text = WireText::Destination;
    let ends = run(&prj, &an, &def).unwrap().rows;
    assert_eq!(ends.len(), 2 * wires, "a row per end");
    for wire in ends.chunks(2) {
        assert_eq!((wire[0][1].as_str(), wire[1][1].as_str()), ("1", "1"));
        let group = format!("{} – {}", wire[1][0], wire[0][0]);
        assert_eq!([&wire[0][2], &wire[1][2]], [&group, &group], "each end shows the other one");
    }
}

/// The connection list as a definition over the connections of the analysis.
fn connection_list() -> ReportDef {
    ReportDef {
        name: "connection_list".into(),
        root: ReportRoot::Connection,
        columns: vec![
            col("Wire no.", "number", 0.8),
            col("Potential", "potential", 1.0),
            col("From", "from", 1.6),
            col("To", "to", 1.6),
            col("Page", "page", 0.8),
            col("Colour", "color", 0.8),
            col("Cross-section", "cross_section", 1.0),
            col("Cable", "cable", 1.0),
            col("Core", "core", 0.6),
            col("Wire type", "wire_type", 1.0),
        ],
        ..ReportDef::default()
    }
}

/// The connection list without its supply connections, whose source is their potential.
fn without_supply(mut t: Table) -> Table {
    let keep: Vec<bool> = t.rows.iter().map(|r| r[1] != r[2]).collect();
    let mut kept = keep.iter();
    t.rows.retain(|_| *kept.next().unwrap());
    let mut kept = keep.iter();
    t.targets.retain(|_| *kept.next().unwrap());
    t
}

#[test]
fn the_connection_list_runs_from_a_definition_equal_to_its_function() {
    assert!(shipped(ReportKind::ConnectionList).is_step(), "the connection list keeps its function");
    // The function lists the supply connections too: they are no rows of the root.
    assert!(assert_same_with(&connection_list(), ReportKind::ConnectionList, without_supply) > 0, "some project has connections");
}

#[test]
fn a_connection_root_runs_alone_as_with_its_analysis_and_refuses_unknown_names() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let def = ReportDef { columns: vec![col("Key", "connection.key", 1.0), col("From", "from_device", 1.0), col("To", "to_device", 1.0)], ..connection_list() };
    let alone = run_alone(&prj, &def).unwrap();
    assert!(!alone.rows.is_empty());
    assert_eq!(alone.rows, run(&prj, &an, &def).unwrap().rows);
    assert_eq!(alone.targets, without_supply(table(&prj, &an, ReportKind::ConnectionList)).targets, "a row leads to the symbol at its source end");
    let rows = DerivedRows::of(&prj, &an, &ReportRoot::Connection).unwrap();
    let read = |obj: &Object, text: &str| evaluate_text_in(&prj, Some(&rows), obj, text).unwrap().value;
    let tag = |p: openecraft_core::netlist::PinRef| prj.pages[p.page].symbols[p.sym].tag.clone();
    let i = an.connections.iter().position(|c| !c.harness.is_empty() && tag(c.a) != tag(c.b)).unwrap();
    let (c, at) = (&an.connections[i], Object::Derived(DerivedKind::Connection, i as u32));
    assert_eq!((read(&at, "key").text(), read(&at, "potential").text()), (c.key.to_string(), c.potential.clone()));
    assert_eq!((read(&at, "from_device").text(), read(&at, "to_device").text(), read(&at, "harness").text()), (tag(c.a), tag(c.b), c.harness.clone()));
    assert_eq!(read(&at, "to_page").text(), crate::reports::loc_str(&prj, c.b.page, prj.pages[c.b.page].symbols[c.b.sym].pos), "the place of the target end");
    assert_eq!(read(&at, "connection.from"), read(&at, "from"));
    assert!(!prj.info.name.is_empty());
    assert_eq!(read(&at, "project.name").text(), prj.info.name, "the project is reached from every row");
    assert!(matches!(read(&at, "nonsense"), Value::Error(_)), "an unknown name is refused");
    assert!(matches!(read(&at, "marker.text"), Value::Error(_)), "a connection is no marker");
    assert!(matches!(read(&Object::Derived(DerivedKind::Marker, 0), "from"), Value::Error(_)), "a marker is no connection");
    let by_cable = ReportDef { filter: "cable".into(), groups: vec!["cable".into()], columns: vec![col("Cable", "cable", 1.0), ReportColumn { aggregate: Some(Aggregate::Count), ..col("Cores", "core", 0.5) }], ..def.clone() };
    let cables = run(&prj, &an, &by_cable).unwrap();
    assert_eq!(cables.rows.iter().map(|r| r[1].parse::<usize>().unwrap()).sum::<usize>(), an.connections.iter().filter(|c| !c.cable.is_empty()).count());
    let with = |root: ReportRoot, format: &str| check(&prj, &ReportDef { root, columns: vec![col("X", format, 1.0)], ..def.clone() });
    for name in DerivedKind::Connection.names() {
        assert!(with(ReportRoot::Connection, name).is_ok() && with(ReportRoot::Connection, &format!("connection.{name}")).is_ok(), "{name}");
    }
    assert!(with(ReportRoot::Connection, "nonsense").is_err() && with(ReportRoot::Connection, "marker.text").is_err());
    assert!(with(ReportRoot::Marker, "from").is_err() && with(ReportRoot::Device, "connection.key").is_err());
}

#[test]
fn connections_of_one_key_read_their_own_rows() {
    use openecraft_core::geom::p;
    use openecraft_core::model::{Cable, SymbolInst, Wire};
    use openecraft_core::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    prj.symbols.push(UserSymbol { key: "user:point".into(), pins: vec![UserPin::default()], ..Default::default() });
    for (id, x) in [(1, -10.0), (2, 50.0)] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "user:point".into(), tag: format!("-A{id}"), pos: p(x, 0.0), ..Default::default() });
    }
    // Two cores of -W1 side by side between -A1 and -A2.
    let wires = [
        (8, p(-10.0, 0.0), p(0.0, 0.0), ""),
        (9, p(40.0, 0.0), p(50.0, 0.0), ""),
        (10, p(0.0, 0.0), p(40.0, 0.0), "OG"),
        (11, p(0.0, 0.0), p(0.0, 20.0), ""),
        (12, p(0.0, 20.0), p(40.0, 20.0), "WH"),
        (13, p(40.0, 20.0), p(40.0, 0.0), ""),
    ];
    for (id, a, b, core) in wires {
        let cable = if core.is_empty() { String::new() } else { "-W1".to_string() };
        prj.pages[0].wires.push(Wire { id, a, b, explicit_junctions: Some(true), cable, core: core.into(), color: core.into(), ..Default::default() });
    }
    prj.cables.push(Cable { id: 90, tag: "-W1".into(), cores: "OG WH".into(), ..Default::default() });
    let an = Analysis::build(&prj);
    let def = ReportDef {
        filter: "route_traced".into(),
        sorts: vec![ReportSort { format: "core".into(), descending: false }],
        columns: ["key", "connection.core", "color", "route_traced"].map(|f| col("X", f, 1.0)).to_vec(),
        ..connection_list()
    };
    assert_eq!(run(&prj, &an, &def).unwrap().rows, [["1:0-2:0", "OG", "OG", "true"], ["1:0-2:0", "WH", "WH", "true"]]);
}

/// F06.15: a format of a connection gives the tightening torque its parts tell for the clamps at its ends, nothing for a
/// clamp nothing is known of.
#[test]
fn a_connection_gives_the_torque_of_its_clamps() {
    let mut prj = demo_project();
    let mut part = openecraft_core::panel::part_by_number(&prj, &prj.devices["-K1"].parts[0].number).unwrap().into_owned();
    part.connection_points = part.connection_points_or_default().0;
    part.connection_points.iter_mut().for_each(|c| (c.min_torque, c.max_torque) = (0.8, 1.2));
    prj.parts.retain(|p| p.number != part.number);
    prj.parts.push(part);
    let an = Analysis::build(&prj);
    let def = ReportDef { columns: ["from", "from_torque", "to", "to_torque"].map(|f| col("X", f, 1.0)).to_vec(), ..connection_list() };
    let rows = run(&prj, &an, &def).unwrap().rows;
    let torque = |at: &str| rows.iter().flat_map(|r| [(&r[0], &r[1]), (&r[2], &r[3])]).find(|(p, _)| *p == at).map(|(_, t)| t.as_str());
    assert_eq!((torque("-K1:A1"), torque("-K1:53")), (Some("0.8 – 1.2"), Some("")), "{rows:?}");
}

#[test]
fn the_data_of_a_connection_is_shown_as_typed_and_says_whether_it_is_drawn() {
    let prj = demo_project();
    let mut an = Analysis::build(&prj);
    let values = ["007", "1.20", "2,5 mm²", "true", "1/4\"", "", "1e3"];
    for (i, c) in Arc::make_mut(&mut an.connections).iter_mut().enumerate() {
        let v = |k: usize| values[(i + k) % values.len()].to_string();
        (c.number, c.cross_section, c.core, c.wire_type, c.color, c.route_traced) = (v(0), v(1), v(2), v(3), v(4), i % 2 == 0);
    }
    assert!(an.connections.len() > values.len());
    let (new, old) = (run(&prj, &an, &connection_list()).unwrap(), without_supply(table(&prj, &an, ReportKind::ConnectionList)));
    assert_eq!((new.rows, new.targets), (old.rows, old.targets));
    let drawn = ReportDef { filter: "route_traced".into(), columns: vec![col("Key", "key", 1.0)], ..connection_list() };
    let keys: Vec<String> = an.connections.iter().step_by(2).map(|c| c.key.to_string()).collect();
    assert_eq!(run(&prj, &an, &drawn).unwrap().rows.concat(), keys);
}

#[test]
fn every_definition_without_a_code_step_declares_its_reads() {
    let mut prj = demo_project();
    let def = |i: usize, root: ReportRoot| ReportDef { name: format!("def_{i}"), root, columns: vec![col("Name", "name", 1.0)], ..ReportDef::default() };
    prj.forms.report_defs = ReportRoot::ALL.iter().enumerate().map(|(i, r)| def(i, r.clone())).collect();
    prj.forms.report_defs.push(ReportDef { name: "stepped".into(), code: "step".into(), ..def(99, ReportRoot::Device) });
    prj.forms.report_defs.push(ReportDef { name: "newer".into(), ..def(99, ReportRoot::Unknown("later_root".into())) });
    let mut reg = openecraft_core::ext::Registry::default();
    reg.report_step("step", "Step", |_, _, t| Ok(t));
    let steps = steps_of(&reg);
    let reports = reports(&prj, &steps);
    assert_eq!(reports.len(), ReportRoot::ALL.len() + 2);
    for (r, d) in reports.iter().zip(&prj.forms.report_defs) {
        if d.code.is_empty() && d.unknown().is_none() {
            assert!(r.reads.is_some() && r.stamp.is_some() && r.key.is_some(), "{:?}", d.root);
            assert_eq!(r.areas, areas(d), "{:?}", d.root);
            assert!(r.areas.starts_with(&PROJECT) && r.areas.ends_with(root_areas(&d.root)));
        } else {
            assert!(r.reads.is_none() && r.key.is_none() && r.areas.is_empty(), "a code step or an unknown root reads everything");
        }
    }

    // The same definitions give the same keys; a changed column gives another.
    let again = super::reports(&prj, &steps);
    assert!(reports.iter().zip(&again).all(|(a, b)| a.key == b.key));
    prj.forms.report_defs[0].columns[0].format = "page.name".into();
    assert_ne!(super::reports(&prj, &steps)[0].key, reports[0].key);
    assert_eq!(super::reports(&prj, &steps)[1].key, reports[1].key);
}

/// The steps of `reg` by name, as `Plugins` gives them to a report source.
fn steps_of(reg: &openecraft_core::ext::Registry) -> ReportSteps {
    reg.report_steps.iter().map(|s| (s.name.clone(), s.clone())).collect()
}

#[test]
fn a_definition_with_a_declared_step_reads_its_areas_and_those_of_the_step() {
    let mut prj = demo_project();
    prj.forms.report_defs = vec![ReportDef { name: "nets".into(), root: ReportRoot::Net, code: "step".into(), columns: vec![col("Name", "name", 1.0)], ..ReportDef::default() }];
    let declared = |reg: &mut openecraft_core::ext::Registry| {
        reg.report_step_reads("step", "Step", &[Area::Layout, Area::Netlist], |rd, mut t| {
            t.push(vec![rd.view(&[Area::Layout]).layout.enclosures.len().to_string()], None);
            Ok(t)
        });
    };
    let mut reg = openecraft_core::ext::Registry::default();
    declared(&mut reg);
    let steps = steps_of(&reg);
    let r = &reports(&prj, &steps)[0];
    assert!(r.reads.is_some());
    let mut wanted = areas(&prj.forms.report_defs[0]);
    wanted.push(Area::Layout);
    assert_eq!(r.areas, wanted, "the union, each area once");
    assert_eq!(reports(&prj, &steps)[0].key, r.key, "the same step and definition give the same key");

    // The step registered again (a plugin loaded again) is another: its definitions get another key.
    let mut again = openecraft_core::ext::Registry::default();
    declared(&mut again);
    assert_ne!(reports(&prj, &steps_of(&again))[0].key, r.key);

    // The step runs through the reader and through `run` alike.
    let an = Analysis::build(&prj);
    let through = (r.reads.as_ref().unwrap())(&Reader::plain(&prj, &an)).unwrap();
    assert_eq!(through, (r.run)(&prj, &an).unwrap());
    assert_eq!(through.rows.last().unwrap(), &vec![prj.layout.enclosures.len().to_string()]);
}

#[test]
fn a_further_placement_adds_no_function_and_no_connection_points() {
    let mut prj = demo_project();
    let f = prj.pages.iter().flat_map(|pg| &pg.symbols).find(|s| s.tag == "-M1").unwrap().clone();
    prj.pages.push(Page::new(9000, "9000", "", PageKind::Schematic));
    let tables = |prj: &Project| {
        let an = Analysis::build(prj);
        [(ReportRoot::Function, "function.symbol"), (ReportRoot::ConnectionPoint, "connection_point.point")]
            .map(|(root, format)| run(prj, &an, &ReportDef { root, columns: vec![col("X", format, 1.0)], ..ReportDef::default() }).unwrap().rows)
    };
    let alone = tables(&prj);
    prj.pages.last_mut().unwrap().symbols.push(openecraft_core::model::SymbolInst { id: 9001, sym: f.sym, pins: f.pins, tag: f.tag, function: f.id, ..Default::default() });
    assert!(alone.iter().all(|rows| !rows.is_empty()));
    assert_eq!(tables(&prj), alone);
}

#[test]
fn the_cells_of_a_report_keep_their_links_through_a_scheme_and_a_page() {
    let prj = demo_project();
    let def = ReportDef {
        root: ReportRoot::Device,
        columns: vec![
            col("Device", "device.tag", 1.0),
            ReportColumn { optional: true, ..col("Nothing", "\"\"", 1.0) },
            col("Place", "link(device.tag, device) & \" on \" & style(device.tag, bold: true)", 1.0),
        ],
        ..ReportDef::default()
    };
    let t = run_alone(&prj, &def).unwrap();
    assert!(t.rows.len() > 2);
    let check = |t: &Table| {
        for (i, row) in t.rows.iter().enumerate() {
            assert_eq!(row[1], format!("{0} on {0}", row[0]), "the cell is the plain text");
            let [cell] = t.parts_of(i) else { panic!("one cell of {row:?} has parts") };
            assert_eq!((cell.column, cell.rich.text()), (1, row[1].clone()));
            let (_, (page, id)) = cell.targets[0];
            assert_eq!(prj.pages[page].symbols.iter().find(|s| s.id == id).unwrap().tag, row[0]);
        }
    };
    check(&t);
    // The rows of a form in another order take their parts along.
    let form = openecraft_core::forms::ReportForm { sort: vec![openecraft_core::forms::SortKey { column: "Device".into(), descending: true }], ..Default::default() };
    let sorted = openecraft_core::report_blocks::scheme_table(&t, Some(&form));
    assert_ne!(sorted.rows, t.rows);
    check(&sorted);
    // A report whose formats have no parts keeps nothing.
    let plain = run_alone(&prj, &ReportDef { root: ReportRoot::Device, columns: vec![col("Device", "device.tag", 1.0)], ..ReportDef::default() }).unwrap();
    assert!(plain.parts.is_empty());
}

#[test]
fn a_grouped_row_lists_its_values_with_their_links() {
    let prj = demo_project();
    let def = ReportDef {
        root: ReportRoot::Function,
        groups: vec!["page.name".into()],
        columns: vec![col("Page", "page.name", 1.0), ReportColumn { aggregate: Some(Aggregate::List), ..col("Functions", "link(function.position, function)", 1.0) }],
        ..ReportDef::default()
    };
    let t = run_alone(&prj, &def).unwrap();
    let (i, _) = t.rows.iter().enumerate().find(|(_, r)| r[1].contains(", ")).expect("a page with several functions");
    let cell = &t.parts_of(i)[0];
    assert_eq!(cell.rich.text(), t.rows[i][1]);
    assert!(cell.targets.len() > 1);
}

/// Roadmap F13.4: an accessory list is stored among the parts, but a report about the parts does not list it.
#[test]
fn a_report_of_the_parts_leaves_out_the_accessory_lists() {
    let mut prj = demo_project();
    let def = ReportDef { root: ReportRoot::Part, columns: vec![col("Part", "part.number", 1.0)], ..ReportDef::default() };
    let before = run(&prj, &Analysis::build(&prj), &def).unwrap().rows;
    assert_eq!(before.len(), prj.parts.len());
    prj.parts.push(openecraft_core::parts::accessory::new_list("LIST.1".into(), "Contacts"));
    assert_eq!(run(&prj, &Analysis::build(&prj), &def).unwrap().rows, before);
}

/// The rows of the terminal strips as they were before issue #2342, which went through all pages several times for every
/// strip and through the whole net for every connection point.
fn strips_before(prj: &Project, nl: &Netlist, open: &Netlist) -> Vec<(Vec<Value>, Target)> {
    use openecraft_core::strips as of;
    let count = |n: usize| Value::Num(n as f64);
    let mut rows = Vec::new();
    for strip in of::strip_tags(prj) {
        let terms = of::terminals(prj, &strip);
        let layout = of::strip_layout(prj, &strip);
        let spares = prj.strips.get(&strip).map(|d| d.spares).unwrap_or(0);
        let connected = of::rows(prj, &strip, nl, open).iter().filter(|r| r.terminal.is_some() && !(r.external.is_empty() && r.internal.is_empty())).count();
        let mut parts: BTreeMap<&str, usize> = BTreeMap::new();
        for e in layout.iter().filter(|e| !e.part.is_empty()) {
            *parts.entry(e.part.as_str()).or_default() += 1;
        }
        let parts: Vec<String> = parts.iter().map(|(p, n)| if *n > 1 { format!("{n}× {p}") } else { p.to_string() }).collect();
        let mut pages: Vec<String> = terms.iter().map(|t| prj.pages[t.page].name.clone()).collect();
        pages.dedup();
        let enclosure = prj.layout.find_device(&strip).map(|(e, _)| prj.layout.enclosures[e].name.clone()).unwrap_or_default();
        let length: f32 = layout.iter().map(|e| e.width).sum();
        let values = vec![
            text_value(&strip),
            text_value(&prj.devices.get(&strip).map(|d| d.description.clone()).unwrap_or_default()),
            text_value(&enclosure),
            count(terms.len()),
            Value::Num(f64::from(spares)),
            count(connected),
            count(of::strip_jumpers(prj, &strip).len()),
            measured(length, UnitGroup::Length, "mm"),
            text_value(&format!("{length:.1}")),
            text_value(&parts.join(", ")),
            text_value(&pages.join(", ")),
            // No strip of the examples is left out of the overview (F08.1).
            Value::Bool(true),
        ];
        rows.push((values, terms.first().map(|t| (t.page, t.id))));
    }
    rows
}

#[test]
fn the_terminal_strips_are_those_before_on_the_examples() {
    let examples = EXAMPLES.iter().map(|e| (e.key, (e.build)()));
    for (name, prj) in examples.chain([("scale", openecraft_core::sample::scale_project(40))]) {
        let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
        assert_eq!(strips::strips(&prj, &nl, &open).rows, strips_before(&prj, &nl, &open), "{name}");
    }
}

/// Issue #2342: every strip went through all pages, so the overview grew with the square of the project.
#[test]
fn the_terminal_strips_go_through_the_pages_as_often_for_many_strips_as_for_few() {
    let walks = |pages: usize| {
        let prj = openecraft_core::sample::scale_project(pages);
        let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
        let before = openecraft_core::strips::walks();
        (strips::strips(&prj, &nl, &open).rows.len(), openecraft_core::strips::walks() - before)
    };
    let ((few, small), (many, large)) = (walks(12), walks(48));
    assert!(many > 2 * few, "{few} and {many} strips");
    assert_eq!((small, large), (2, 2));
}

/// F06.4: a report in another language has the names of the wire colours in it, those of the project by its dictionary.
#[test]
fn the_colour_of_a_connection_is_named_in_the_language_of_the_report() {
    let mut prj = demo_project();
    prj.wire_defaults.colors.push(openecraft_core::potentials::ColorCode { code: "LBU".into(), name: "light blue".into(), rgb: [120, 190, 240] });
    prj.languages.source = "en".into();
    prj.languages.targets = vec!["de".into()];
    assert!(openecraft_core::translation::missing_words(&prj, "de").iter().any(|w| w.text == "light blue" && w.places[0].object == "LBU"));
    prj.languages.dictionary.entry("light blue".into()).or_default().insert("de".into(), "hellblau".into());
    let mut an = Analysis::build(&prj);
    for (i, c) in Arc::make_mut(&mut an.connections).iter_mut().enumerate() {
        c.color = ["LBU", "BK"][i % 2].into();
    }
    let def = ReportDef { columns: vec![col("Colour", "color_name", 1.0)], ..connection_list() };
    let first = |prj: &Project| run(prj, &an, &def).unwrap().rows[..2].concat();
    assert_eq!(first(&prj), ["light blue", "black"]);
    assert_eq!(openecraft_core::translation::with_language(&prj, "de", first), ["hellblau", "schwarz"]);
}

/// F06.6: a format reads the description of the definition point on a connection.
#[test]
fn a_connection_gives_the_description_of_its_definition_point() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let (i, c) = an.connections.iter().enumerate().find(|(_, c)| c.joint.is_empty() && !c.wires.is_empty()).unwrap();
    let (page, line) = c.wires[0];
    let pos = prj.pages[page].wires.iter().find(|w| w.id == line).unwrap().at_share(0.5);
    let mut point = openecraft_core::conndef::adopt_on(&prj, &an.open, page, line, pos);
    (point.id, point.description) = (prj.new_id(), "Twist with W2".into());
    prj.pages[page].conn_defs.push(point);
    let an = Analysis::build(&prj);
    let def = ReportDef { columns: vec![col("Remark", "description", 1.0)], ..connection_list() };
    assert_eq!(run(&prj, &an, &def).unwrap().rows[i], ["Twist with W2"]);
}

/// F06.6, F06.13: a format reads how the two ends of a connection are made and its place in its net.
#[test]
fn a_connection_gives_its_wire_ends_and_its_place_in_the_net() {
    let mut prj = demo_project();
    (prj.layout.ferrules, prj.layout.twin_ferrules) = (true, false);
    let an = Analysis::build(&prj);
    let (i, c) = an.connections.iter().enumerate().find(|(_, c)| c.joint.is_empty() && c.cable.is_empty() && openecraft_core::production::cross_section_mm2(&c.cross_section) == Some(2.5)).unwrap();
    let [from, to] = [c.a, c.b].map(|p| pin_designation(&prj, p));
    prj.layout.terminations.push(openecraft_core::production::WireTermination { at: from.as_str().into(), to: to.as_str().into(), kind: openecraft_core::production::Termination::Ring, sleeve: 0.0, cut: 0.0 });
    let an = Analysis::build(&prj);
    let strip = an.ends.end(&prj, &from, &to, "2.5 mm²").unwrap().strip;
    let strip = format!("{strip} mm");
    let columns = ["from_termination", "from_termination_code", "to_termination_code", "from_strip", "net", "net_index", "from_end_part"];
    let def = ReportDef { columns: columns.map(|f| col("X", f, 1.0)).to_vec(), ..connection_list() };
    let rows = run(&prj, &an, &def).unwrap().rows;
    assert_eq!(rows[i][..5], ["Ring terminal", "ring", "ferrule", strip.as_str(), an.connections[i].net.as_str()]);
    let before = an.connections[..=i].iter().filter(|c| c.net == an.connections[i].net).count();
    assert_eq!(rows[i][5], before.to_string());
    assert!(!rows[i][6].is_empty());
    // Read through the queries too, whose view of the project has the layout.
    assert_eq!(run_alone(&prj, &def).unwrap().rows, run(&prj, &an, &def).unwrap().rows);
}

/// F06.3: what joins the ends of a connection and how the project holds it, as columns and filters.
#[test]
fn connections_are_filtered_by_kind_and_administration() {
    use openecraft_core::model::connection::PinKey;
    use openecraft_core::model::{ConnDef, JumperKind};
    use openecraft_core::netlist::Connection;
    let mut prj = demo_project();
    let ends: Vec<u64> = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.sym == "lamp").map(|s| s.id).take(2).collect();
    prj.pages[0].conn_defs.push(ConnDef { id: 999_999, from: Some(PinKey(ends[0], 0)), to: Some(PinKey(ends[1], 1)), number: "U1".into(), part: "LAPP.4520".into(), length: 2.5, ..Default::default() });
    let an = Analysis::build(&prj);
    let list = |filter: &str| {
        let def = ReportDef { filter: filter.into(), columns: ["number", "connection.kind", "administration"].map(|f| col("X", f, 1.0)).to_vec(), ..connection_list() };
        run(&prj, &an, &def).unwrap().rows
    };
    assert_eq!(list("administration = \"unplaced\""), [["U1", "wire", "unplaced"]]);
    let def = ReportDef { filter: "length > 2 m".into(), columns: ["number", "connection.part", "connection.length"].map(|f| col("X", f, 1.0)).to_vec(), ..connection_list() };
    assert_eq!(run(&prj, &an, &def).unwrap().rows, [["U1", "LAPP.4520", "2.5 m"]]);
    let cores = list("kind = \"cable\"");
    assert_eq!(cores.len(), an.connections.iter().filter(|c| c.joint.is_empty() && !c.cable.is_empty()).count());
    assert!(!cores.is_empty());
    // One of each value.
    let c = |joint: &'static str, cable: &str, wires: &[(usize, u64)], planned: bool| {
        let c = Connection { joint, cable: cable.into(), wires: wires.into(), planned, ..an.connections[0].clone() };
        (c.kind(), c.administration())
    };
    assert_eq!(c("", "", &[(0, 1)], false), ("wire", "placed"));
    assert_eq!(c("", "-W1", &[(0, 1)], false), ("cable", "placed"));
    assert_eq!(c("", "", &[], false), ("wire", "direct"));
    assert_eq!(c("", "", &[], true), ("wire", "unplaced"));
    for (kind, name) in [(JumperKind::PlugIn, "jumper"), (JumperKind::Saddle, "saddle_jumper"), (JumperKind::Wire, "wire_jumper"), (JumperKind::Busbar, "busbar")] {
        assert_eq!(c(kind.code(), "", &[], false), (name, "jumper"));
    }
    assert_eq!(c(JumperKind::RAIL, "", &[], false), ("rail", "jumper"));
}

/// F06.12: a net gives the frequency and the counter potentials of its potential.
#[test]
fn a_net_gives_the_frequency_and_the_counter_potentials() {
    let mut prj = demo_project();
    let l1 = prj.potentials.iter_mut().find(|p| p.name == "L1").unwrap();
    (l1.frequency, l1.counters) = (50.0, vec!["N".into(), "L2".into()]);
    let an = Analysis::build(&prj);
    let def = ReportDef { root: ReportRoot::Net, filter: "name = \"L1\"".into(), columns: ["frequency", "counter_potentials"].map(|f| col("X", f, 1.0)).to_vec(), ..ReportDef::default() };
    let rows = run(&prj, &an, &def).unwrap().rows;
    assert_eq!(rows, [["50 Hz", "N, L2"]]);
}
