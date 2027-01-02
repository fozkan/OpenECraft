use openecraft_analysis::{builtin_reports, page_svg};
use openecraft_core::forms::{self, ReportForm, ReportScheme};
use openecraft_core::model::*;
use openecraft_core::report_blocks::*;
use openecraft_core::sample::demo_project;
use openecraft_core::forms::{FilterOp, RowFilter, SortKey};

/// Generates all report blocks with the built-in reports.
fn generate_all(prj: &mut Project) -> Result<usize, String> {
    let reports = builtin_reports(prj);
    generate_all_with(prj, reports)
}

fn block(name: &str, kind: ReportKind) -> ReportBlock {
    ReportBlock { name: name.into(), kind: kind.into(), ..Default::default() }
}

fn block_pages_of(prj: &Project, name: &str) -> Vec<usize> {
    report_pages(prj, Some(name))
}

#[test]
fn group_filter_and_whole_report_blocks() {
    let mut prj = demo_project();
    prj.report_blocks.push(ReportBlock { groups: "-Y*".into(), ..block("None", ReportKind::TerminalDiagram) });
    prj.report_blocks.push(ReportBlock { per_group: false, ..block("All", ReportKind::DeviceList) });
    prj.settle_report_blocks();
    let pages = generate_all(&mut prj).unwrap();
    assert_eq!(pages, 1, "no strip matches -Y*, the device list fits one page");
    let all = block_pages_of(&prj, "All");
    let an = openecraft_analysis::checked_analysis(&prj);
    let t = page_table(&prj, &an, all[0]).unwrap();
    assert_eq!(t.rows.len(), an.report(&prj, ReportKind::DeviceList).unwrap().rows.len());
    // The block is saved with the project.
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.report_blocks, prj.report_blocks);
    assert_eq!(back.pages[all[0]].report, prj.pages[all[0]].report);
}

#[test]
fn a_block_keeps_an_empty_page_while_no_group_has_rows() {
    let mut prj = demo_project();
    prj.report_blocks.push(ReportBlock { groups: "-Y*".into(), ..block("Strips", ReportKind::TerminalDiagram) });
    prj.settle_report_blocks();
    let an = openecraft_analysis::checked_analysis(&prj);
    assert_eq!(generate(&mut prj, &an, 0), Ok(0), "no page without the option");
    prj.report_blocks[0].empty_page = true;
    assert_eq!(out_of_date_blocks(&prj, || openecraft_analysis::checked_analysis(&prj)), [Some(true)]);
    assert_eq!(generate(&mut prj, &an, 0), Ok(1));
    let page = block_pages_of(&prj, "Strips")[0];
    let (id, name) = (prj.pages[page].id, prj.pages[page].name.clone());
    // It shows the groups of the block only, not the rows of every other strip.
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(!an.report(&prj, ReportKind::TerminalDiagram).unwrap().rows.is_empty());
    assert!(page_table(&prj, &an, page).unwrap().rows.is_empty());
    assert!(page_svg(&prj, page).contains("Terminal diagram"));
    assert_eq!(out_of_date_blocks(&prj, || openecraft_analysis::checked_analysis(&prj)), [Some(false)]);
    assert_eq!(Project::from_json(&prj.to_json()).unwrap().report_blocks, prj.report_blocks);

    // The first group with rows takes the page over, and the last one leaves it.
    assert_eq!(set_groups(&mut prj, &an, "Strips", "-X1"), Ok(1));
    let part = prj.pages[page].report.clone().unwrap();
    assert_eq!((prj.pages[page].id, &prj.pages[page].name, part.group.as_deref(), part.groups.as_str()), (id, &name, Some("-X1"), ""));
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(!page_table(&prj, &an, page).unwrap().rows.is_empty());
    assert_eq!(set_groups(&mut prj, &an, "Strips", "-Y*"), Ok(1));
    let part = prj.pages[page].report.clone().unwrap();
    assert_eq!((prj.pages[page].id, &prj.pages[page].name, part.group, part.groups.as_str()), (id, &name, None, "-Y*"));
    // Other groups without rows: the page has to follow, though nothing it shows changed.
    prj.report_blocks[0].groups = "-Z*".into();
    let now = |prj: &Project| out_of_date_blocks(prj, || openecraft_analysis::checked_analysis(prj));
    assert_eq!(now(&prj), [Some(true)]);
    assert_eq!(generate(&mut prj, &an, 0), Ok(1));
    assert_eq!((prj.pages[page].id, prj.pages[page].report.as_ref().unwrap().groups.as_str()), (id, "-Z*"));
    assert_eq!(now(&prj), [Some(false)]);
    // Without the option the page goes again.
    prj.report_blocks[0].empty_page = false;
    assert_eq!(generate(&mut prj, &an, 0), Ok(0));
    assert!(block_pages_of(&prj, "Strips").is_empty());
}

#[test]
fn a_block_that_follows_the_project_keeps_its_page_when_the_last_group_goes() {
    let mut prj = demo_project();
    prj.report_blocks.push(ReportBlock { auto: true, empty_page: true, ..block("Cables", ReportKind::CableConnections) });
    let an = openecraft_analysis::checked_analysis(&prj);
    assert_eq!(follow(&mut prj, &an), 1);
    let ids = |prj: &Project| block_pages_of(prj, "Cables").into_iter().map(|i| prj.pages[i].id).collect::<Vec<_>>();
    let first = ids(&prj);
    prj.report_blocks[0].groups = "none".into();
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(outdated(&prj, &an));
    assert_eq!(follow(&mut prj, &an), 1);
    assert_eq!(ids(&prj), first[..1], "one page stays");
    assert!(!outdated(&prj, &an), "and is not generated again");
    prj.report_blocks[0].groups = "neither".into();
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(outdated(&prj, &an), "it is limited to the groups before");
    assert_eq!((follow(&mut prj, &an), ids(&prj)), (1, first[..1].to_vec()));
    assert!(!outdated(&prj, &an));
}

#[test]
fn line_up_pages_draw_the_strip() {
    let mut prj = demo_project();
    prj.report_blocks.push(block("Line-up", ReportKind::TerminalLineup));
    generate_all(&mut prj).unwrap();
    let page = block_pages_of(&prj, "Line-up")[0];
    let an = openecraft_analysis::checked_analysis(&prj);
    let t = page_table(&prj, &an, page).unwrap();
    let labels: Vec<&str> = t.lineup.iter().filter(|b| !b.accessory).map(|b| b.label.as_str()).collect();
    assert_eq!(labels, vec!["1", "2", "3", "PE"]);
    assert_eq!(t.lineup.len(), t.rows.len());
    let svg = page_svg(&prj, page);
    assert!(svg.contains(">PE<"));
}

#[test]
fn report_pages_are_output_into_other_projects() {
    let mut src = demo_project();
    src.info.name = "Conveyor".into();
    src.report_blocks.push(block("Terminals", ReportKind::TerminalDiagram));
    generate_all(&mut src).unwrap();
    let an = openecraft_analysis::checked_analysis(&src);
    let pages = report_pages(&src, Some("Terminals"));
    let mut target = Project::default();
    target.info.name = "Plant".into();
    assert_eq!(output_to_project(&src, &an, &pages, &mut target), Ok(1));
    assert_eq!(target.pages.len(), 2);
    let out = target.pages.len() - 1;
    let frozen = target.pages[out].report.as_ref().and_then(|r| r.frozen.clone()).unwrap();
    assert_eq!(frozen.source, "Conveyor");
    assert!(frozen.rows.iter().any(|r| r[1] == "PE"));
    // The fixed page does not depend on the target's schematic.
    let an_target = openecraft_analysis::checked_analysis(&target);
    assert_eq!(page_table(&target, &an_target, out).unwrap().rows, frozen.rows);
    let svg = page_svg(&target, out);
    assert!(svg.contains("Output from project Conveyor"));
    // Output again: replaced, not added; through the file as well.
    let all = report_pages(&src, None);
    let (json, n) = output_to_file(&src, &an, &all, &target.to_json()).unwrap();
    assert_eq!(n, all.len());
    let back = Project::from_json(&json).unwrap();
    assert_eq!(back.pages.len(), 1 + all.len());
    assert!(back.pages[1..].iter().all(|p| p.report.as_ref().is_some_and(|r| r.frozen.is_some())));
    let mut ids: Vec<u64> = back.pages.iter().map(|p| p.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), back.pages.len());
}

#[test]
fn renaming_keeps_blocks_schemes_and_pages_together() {
    let mut prj = demo_project();
    prj.forms.schemes.push(ReportScheme { name: "A".into(), kind: ReportKind::TerminalDiagram.into(), form: ReportForm::default() });
    prj.report_blocks.push(ReportBlock { scheme: "A".into(), ..block("Strips", ReportKind::TerminalDiagram) });
    prj.report_blocks.push(block("Other", ReportKind::DeviceList));
    generate_all(&mut prj).unwrap();
    assert!(!rename_block(&mut prj, "Strips", "Other"), "name in use");
    assert!(!rename_block(&mut prj, "Strips", " "));
    assert!(rename_block(&mut prj, "Strips", "Terminals"));
    assert_eq!(report_pages(&prj, Some("Terminals")).len(), 1);
    assert!(report_pages(&prj, Some("Strips")).is_empty());
    forms::rename_scheme(&mut prj, ReportKind::TerminalDiagram, "A", "Workshop").unwrap();
    assert!(forms::rename_scheme(&mut prj, ReportKind::DeviceList, "Workshop", "B").is_err(), "scheme of another report");
    assert_eq!(prj.report_blocks[0].scheme, "Workshop");
    let page = report_pages(&prj, Some("Terminals"))[0];
    assert_eq!(prj.pages[page].report.as_ref().unwrap().scheme, "Workshop");
    // Generating again finds the renamed pages instead of adding new ones.
    let n = prj.pages.len();
    generate_all(&mut prj).unwrap();
    assert_eq!(prj.pages.len(), n);
}

#[test]
fn blocks_generate_one_page_set_per_group_and_replace_them() {
    let mut prj = demo_project();
    prj.forms.schemes.push(ReportScheme { name: "Short".into(), kind: ReportKind::CableConnections.into(), form: ReportForm { rows: 3, ..Default::default() } });
    prj.report_blocks.push(ReportBlock { scheme: "Short".into(), function: "A1".into(), ..block("Cables", ReportKind::CableConnections) });
    let an = openecraft_analysis::checked_analysis(&prj);
    let before = prj.pages.len();
    // -W1 has four cores: two pages with three rows each.
    assert_eq!(generate(&mut prj, &an, 0), Ok(2));
    let pages = block_pages_of(&prj, "Cables");
    assert_eq!(pages.len(), 2);
    assert_eq!(prj.pages.len(), before + 2);
    let names: Vec<String> = pages.iter().map(|&i| prj.pages[i].name.clone()).collect();
    // The page after the first is named after it.
    assert_eq!(names[1], format!("{}.1", names[0]));
    assert_eq!(prj.pages[pages[0]].function, "A1");
    let an = openecraft_analysis::checked_analysis(&prj);
    let first = page_table(&prj, &an, pages[0]).unwrap();
    let second = page_table(&prj, &an, pages[1]).unwrap();
    assert_eq!((first.rows.len(), second.rows.len()), (3, 1));
    assert!(first.continued && !second.continued);
    assert_eq!(first.title, "Cable connection diagram -W1");
    assert_eq!(second.rows[0][4], "GNYE");
    // Generating again keeps place, page names and PDM links.
    let link = openecraft_core::model::integration::DocLink { number: "DOC-W1".into(), ..Default::default() };
    prj.integration.page_links.insert(prj.pages[pages[1]].id, link.clone());
    assert_eq!(generate(&mut prj, &an, 0), Ok(2));
    let again = block_pages_of(&prj, "Cables");
    assert_eq!(again, pages);
    assert_eq!(again.iter().map(|&i| prj.pages[i].name.clone()).collect::<Vec<_>>(), names);
    assert_eq!(prj.integration.page_links.iter().collect::<Vec<_>>(), [(&prj.pages[again[1]].id, &link)]);
    // Released pages stop the block.
    prj.pages[pages[0]].locked = true;
    assert!(generate(&mut prj, &an, 0).is_err());
    assert_eq!(prj.pages.len(), before + 2);
}

/// The scheme and the number of rows of the pages of a block.
fn schemes_of(prj: &Project, name: &str) -> Vec<(String, usize)> {
    let an = openecraft_analysis::checked_analysis(prj);
    block_pages_of(prj, name).into_iter().map(|i| (prj.pages[i].report.as_ref().unwrap().scheme.clone(), page_table(prj, &an, i).unwrap().rows.len())).collect()
}

#[test]
fn a_cable_with_a_scheme_of_its_own_is_reported_with_it() {
    let mut prj = demo_project();
    let scheme = |name: &str, rows: usize| ReportScheme { name: name.into(), kind: ReportKind::CableConnections.into(), form: ReportForm { rows, title: format!("Cable {name}"), ..Default::default() } };
    prj.forms.schemes = vec![scheme("Short", 3), scheme("Pair", 2)];
    prj.report_blocks.push(ReportBlock { scheme: "Short".into(), auto: true, ..block("Cables", ReportKind::CableConnections) });
    let an = openecraft_analysis::checked_analysis(&prj);
    generate(&mut prj, &an, 0).unwrap();
    assert_eq!(schemes_of(&prj, "Cables"), [("Short".to_string(), 3), ("Short".to_string(), 1)]);
    let own = |prj: &mut Project, name: &str| openecraft_core::properties::set(prj, &openecraft_core::properties::Object::Cable("-W1".into()), "cable.report_scheme", name).unwrap();
    // The block follows the project: the pages take the scheme with the next analysis.
    own(&mut prj, "Pair");
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(outdated(&prj, &an));
    assert_eq!(follow(&mut prj, &an), 1);
    assert_eq!(schemes_of(&prj, "Cables"), [("Pair".to_string(), 2), ("Pair".to_string(), 2)]);
    // A new page is named by the title of its scheme, one that was there keeps its description.
    let description = |prj: &Project| prj.pages[block_pages_of(prj, "Cables")[0]].description.clone();
    assert_eq!(description(&prj), "Cable Short -W1");
    let mut anew = prj.clone();
    let id = anew.report_blocks.last().unwrap().id;
    anew.pages.retain(|p| p.report.as_ref().is_none_or(|r| r.block_id != id));
    let an = openecraft_analysis::checked_analysis(&anew);
    follow(&mut anew, &an);
    assert_eq!(description(&anew), "Cable Pair -W1");
    assert!(!outdated(&prj, &openecraft_analysis::checked_analysis(&prj)));
    // A rename takes the name of the cable along.
    openecraft_core::forms::rename_scheme(&mut prj, ReportKind::CableConnections, "Pair", "Two").unwrap();
    assert_eq!(openecraft_core::forms::own_scheme(&prj, "-W1"), "Two");
    assert!(!outdated(&prj, &openecraft_analysis::checked_analysis(&prj)));
    // One this report does not have leaves the scheme of the block.
    own(&mut prj, "Nowhere");
    let an = openecraft_analysis::checked_analysis(&prj);
    follow(&mut prj, &an);
    assert_eq!(schemes_of(&prj, "Cables"), [("Short".to_string(), 3), ("Short".to_string(), 1)]);
    // So does one that groups by another column.
    prj.forms.schemes[1].form.group = "Core".into();
    own(&mut prj, "Two");
    let an = openecraft_analysis::checked_analysis(&prj);
    follow(&mut prj, &an);
    assert_eq!(schemes_of(&prj, "Cables")[0].0, "Short");
    openecraft_core::forms::delete_scheme(&mut prj, ReportKind::CableConnections, "Two").unwrap();
    assert_eq!(openecraft_core::forms::own_scheme(&prj, "-W1"), "");
}

#[test]
fn a_scheme_of_its_own_starts_new_pages_where_its_column_changes() {
    let mut prj = demo_project();
    let scheme = |name: &str, new_page: &[&str]| ReportScheme {
        name: name.into(),
        kind: ReportKind::CableConnections.into(),
        form: ReportForm { rows: 3, new_page: new_page.iter().map(|c| c.to_string()).collect(), ..Default::default() },
    };
    prj.forms.schemes = vec![scheme("Short", &[]), scheme("Cores", &["Core"])];
    prj.report_blocks.push(ReportBlock { scheme: "Short".into(), ..block("Cables", ReportKind::CableConnections) });
    openecraft_core::properties::set(&mut prj, &openecraft_core::properties::Object::Cable("-W1".into()), "cable.report_scheme", "Cores").unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    generate(&mut prj, &an, 0).unwrap();
    // Each of the four cores starts a page; the scheme of the block would give three rows and one.
    assert_eq!(schemes_of(&prj, "Cables"), vec![("Cores".to_string(), 1); 4]);
    assert!(!outdated(&prj, &openecraft_analysis::checked_analysis(&prj)));
}

/// F14.4 and F14.5: the pages of a cable count the headings of the scheme it has of its own, not those of the block.
#[test]
fn a_scheme_of_its_own_groups_its_rows_below_its_headings() {
    let mut prj = demo_project();
    let scheme = |name: &str, headings: &[&str]| ReportScheme {
        name: name.into(),
        kind: ReportKind::CableConnections.into(),
        form: ReportForm { rows: 3, headings: headings.iter().map(|c| c.to_string()).collect(), ..Default::default() },
    };
    prj.forms.schemes = vec![scheme("Short", &[]), scheme("Cores", &["Core"])];
    prj.report_blocks.push(ReportBlock { scheme: "Short".into(), ..block("Cables", ReportKind::CableConnections) });
    openecraft_core::properties::set(&mut prj, &openecraft_core::properties::Object::Cable("-W1".into()), "cable.report_scheme", "Cores").unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    generate(&mut prj, &an, 0).unwrap();
    // A heading above each of the four cores; the next heading does not stay alone at the end of a page.
    assert_eq!(schemes_of(&prj, "Cables"), vec![("Cores".to_string(), 2); 4]);
    assert!(tables_of(&prj, "Cables").iter().all(|t| t.marks[0].kind == RowKind::Heading));
    assert!(!outdated(&prj, &openecraft_analysis::checked_analysis(&prj)));
}

/// The text of the block for its pages takes title, rows and pages from the scheme the cable has of its own.
#[test]
fn the_descriptions_of_the_pages_follow_a_scheme_of_its_own() {
    let mut prj = demo_project();
    let scheme = |name: &str, rows: usize| ReportScheme { name: name.into(), kind: ReportKind::CableConnections.into(), form: ReportForm { rows, title: format!("Cable {name}"), ..Default::default() } };
    prj.forms.schemes = vec![scheme("Short", 3), scheme("Pair", 2)];
    prj.report_blocks.push(ReportBlock { scheme: "Short".into(), auto: true, description: "{report} {page}/{pages} {Core}".into(), ..block("Cables", ReportKind::CableConnections) });
    let texts = |prj: &Project| block_pages_of(prj, "Cables").into_iter().map(|i| prj.pages[i].description.clone()).collect::<Vec<_>>();
    let an = openecraft_analysis::checked_analysis(&prj);
    generate(&mut prj, &an, 0).unwrap();
    assert_eq!(texts(&prj), ["Cable Short 1/2 BN", "Cable Short 2/2 GNYE"]);
    openecraft_core::properties::set(&mut prj, &openecraft_core::properties::Object::Cable("-W1".into()), "cable.report_scheme", "Pair").unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    assert_eq!(follow(&mut prj, &an), 1);
    assert_eq!(texts(&prj), ["Cable Pair 1/2 BN", "Cable Pair 2/2 GY"]);
    assert!(!outdated(&prj, &openecraft_analysis::checked_analysis(&prj)));
}

#[test]
fn a_strip_with_a_scheme_of_its_own_makes_a_block_out_of_date() {
    let mut prj = demo_project();
    let kind = ReportKind::TerminalDiagram;
    prj.forms.schemes.push(ReportScheme { name: "Pair".into(), kind: kind.into(), form: ReportForm { rows: 2, ..Default::default() } });
    prj.report_blocks.push(block("Strips", kind));
    let an = openecraft_analysis::checked_analysis(&prj);
    generate(&mut prj, &an, 0).unwrap();
    let state = |prj: &Project| out_of_date_blocks(prj, || openecraft_analysis::checked_analysis(prj));
    assert_eq!(state(&prj), [Some(false)]);
    let page = block_pages_of(&prj, "Strips")[0];
    let strip = prj.pages[page].report.as_ref().unwrap().group.clone().unwrap();
    openecraft_core::properties::set(&mut prj, &openecraft_core::properties::Object::Device(strip.clone()), "device.report_scheme", "Pair").unwrap();
    assert_eq!(state(&prj), [Some(true)]);
    let an = openecraft_analysis::checked_analysis(&prj);
    generate(&mut prj, &an, 0).unwrap();
    assert_eq!(state(&prj), [Some(false)]);
    for p in prj.pages.iter().filter_map(|p| p.report.as_ref()).filter(|r| r.block == "Strips") {
        assert_eq!(p.scheme, if p.group.as_ref() == Some(&strip) { "Pair" } else { "" });
    }
}

#[test]
fn report_tables_get_totals_shading_and_alignment() {
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|p| p.kind == PageKind::Report(ReportKind::BillOfMaterials.into())).unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    let table = an.report(&prj, ReportKind::BillOfMaterials).unwrap();
    let qty = column(&table, "Qty").unwrap();
    let sum: f64 = table.rows.iter().filter_map(|r| cell_number(&r[qty]).map(|n| n.0)).sum();
    let form = ReportForm {
        totals: vec!["Qty".into()],
        // All rows on the page: the total row follows the last one.
        rows: 80,
        shade_rows: true,
        align: [("Qty".to_string(), openecraft_core::symbols::Anchor::Right)].into(),
        ..Default::default()
    };
    prj.forms.reports.insert(ReportKind::BillOfMaterials.into(), form);
    let t = page_table(&prj, &an, page).unwrap();
    assert_eq!(t.more, 0);
    assert!(t.shade_rows);
    assert_eq!(t.align[qty], openecraft_core::symbols::Anchor::Right);
    assert_eq!(t.align[0], openecraft_core::symbols::Anchor::Left);
    assert_eq!(t.totals[0], "Total");
    assert_eq!(t.totals[qty], format!("{sum}"));
    assert!(openecraft_core::svg::page_svg_with(&prj, &openecraft_analysis::builtin_analysis(&prj), page).contains(">Total<"));
}

#[test]
fn the_sum_of_the_parts_list_follows_the_totals_of_its_form() {
    // The parts list's own sum rows give way to the total row of a form.
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|p| p.kind == PageKind::Report(ReportKind::BillOfMaterials.into())).unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    let table = an.report(&prj, ReportKind::BillOfMaterials).unwrap();
    assert_eq!(table.sum_rows, 1);
    let (description, total) = (column(&table, "Description").unwrap(), column(&table, "Total").unwrap());
    let own = table.rows.last().unwrap()[total].clone();
    assert_eq!(table.rows.last().unwrap()[description], "Sum");
    let mut with = |totals: &[&str], hide_sums: bool| {
        let form = ReportForm { totals: totals.iter().map(|t| t.to_string()).collect(), hide_sums, rows: 500, ..Default::default() };
        prj.forms.reports.insert(ReportKind::BillOfMaterials.into(), form);
        let t = page_table(&prj, &an, page).unwrap();
        assert!(!t.rows.iter().any(|r| r[description] == "Sum"), "{totals:?}");
        assert_eq!(t.rows.len(), table.rows.len() - 1);
        t.totals
    };
    // A form sums the prices in its total row, with the columns it sums itself.
    let sums = with(&[], false);
    assert_eq!((sums[0].as_str(), sums[total].as_str()), ("Total", own.as_str()));
    let qty = column(&table, "Qty").unwrap();
    let both = with(&["Qty"], false);
    assert!(!both[qty].is_empty());
    assert_eq!(both[total], own);
    // Issue #833: with the sum of the prices switched off, no total row but that of the form.
    assert!(with(&[], true).is_empty());
    let only = with(&["Qty"], true);
    assert_eq!((only[0].as_str(), only[qty].as_str(), only[total].as_str()), ("Total", both[qty].as_str(), ""));
}

#[test]
fn schemes_filter_and_sort_the_rows() {
    let prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    let table = &an.report(&prj, ReportKind::ConnectionList).unwrap();
    let form = ReportForm {
        filters: vec![RowFilter { column: "Cable".into(), op: FilterOp::Equals, value: "-w1".into(), ..Default::default() }],
        sort: vec![SortKey { column: "Core".into(), descending: true }],
        ..Default::default()
    };
    let t = scheme_table(table, Some(&form));
    let cores: Vec<&str> = t.rows.iter().map(|r| r[8].as_str()).collect();
    assert_eq!(cores, vec!["GY", "GNYE", "BN", "BK"]);
    assert_eq!(t.rows.len(), t.targets.len());
    // Negated: all the others; switched off: all rows.
    let shown = |f: RowFilter| scheme_table(table, Some(&ReportForm { filters: vec![f], ..Default::default() })).rows.len();
    let negated = RowFilter { negated: true, ..form.filters[0].clone() };
    assert_eq!(shown(negated.clone()), table.rows.len() - 4);
    assert_eq!(shown(RowFilter { inactive: true, ..negated }), table.rows.len());
    // Unknown columns are ignored.
    let form = ReportForm { filters: vec![RowFilter { column: "Nope".into(), op: FilterOp::Empty, ..Default::default() }], ..Default::default() };
    assert_eq!(scheme_table(table, Some(&form)).rows.len(), table.rows.len());
    assert!(RowFilter { op: FilterOp::NotEmpty, ..Default::default() }.passes("x"));
    assert!(RowFilter { op: FilterOp::StartsWith, value: "-K".into(), ..Default::default() }.passes("-k1:A1"));
}

/// A report page added on its own.
fn report_page(prj: &mut Project, kind: ReportKind) -> usize {
    let id = prj.new_id();
    let page = Page::new(id, "R1", "", PageKind::Report(kind.into()));
    prj.pages.push(page);
    prj.pages.len() - 1
}

#[test]
fn a_page_shows_some_groups_and_columns() {
    let mut prj = demo_project();
    let pi = report_page(&mut prj, ReportKind::DeviceList);
    let an = openecraft_analysis::checked_analysis(&prj);
    let table = an.report(&prj, ReportKind::DeviceList).unwrap();
    let all = page_table(&prj, &an, pi).unwrap();
    let names = groups(&table, 0);
    assert!(names.len() > 2, "{names:?}");
    let hide = table.header_keys()[1].to_string();
    let part = prj.pages[pi].report.get_or_insert_with(Default::default);
    part.groups = format!("{}, {}", names[0], names[2]);
    part.view.hidden = vec![hide.clone()];
    let t = page_table(&prj, &an, pi).unwrap();
    assert!(!t.rows.is_empty());
    assert!(t.rows.iter().all(|r| r[0] == names[0] || r[0] == names[2]), "{:?}", t.rows);
    assert_eq!(t.headers.len() + 1, all.headers.len());
    assert!(!t.headers.contains(&hide));
}

/// A page draws the terminal diagram graphically or as a table, as it says; with
/// *direct* only the devices wired to each terminal, and a hidden column the graphic can
/// leave out stays empty there.
#[test]
fn the_terminal_diagram_page_chooses_form_targets_and_columns() {
    let mut prj = demo_project();
    for t in ["1", "2"] {
        openecraft_core::strips::set_jumper(&mut prj, "-X1", t, 1);
    }
    let pi = report_page(&mut prj, ReportKind::TerminalDiagram);
    let an = openecraft_analysis::checked_analysis(&prj);
    let view = &mut prj.pages[pi].report.get_or_insert_with(Default::default).view;
    view.graphic = Some(true);
    view.potential = true;
    view.hidden = vec!["Potential".into(), "Function text".into()];
    let t = page_table(&prj, &an, pi).unwrap();
    assert!(t.graphic);
    let all = an.report(&prj, ReportKind::TerminalDiagram).unwrap();
    assert_eq!(t.headers.len(), all.headers.len(), "the graphic keeps every column");
    assert!(t.rows.iter().filter(|r| r[1] != "Plug-in jumper").all(|r| r[6].is_empty()), "the potential left out");
    assert_eq!(t.headers[6], "", "nor its header");
    assert!(!t.headers[7].is_empty(), "the location keeps its header");
    // The row of the jumper keeps its terminals (they stand in the function text column).
    let jumper = t.rows.iter().find(|r| r[1] == "Plug-in jumper").expect("jumper row");
    assert!(!jumper[8].is_empty(), "{jumper:?}");
    // Only the devices wired directly (the default): the external column holds the wired one.
    prj.pages[pi].report.as_mut().unwrap().view.potential = false;
    let t = page_table(&prj, &an, pi).unwrap();
    let one = t.rows.iter().position(|r| r[0] == "-X1" && r[1] == "1").unwrap();
    let full = all.rows.iter().find(|r| r[0] == "-X1" && r[1] == "1").unwrap();
    assert_eq!(t.rows[one][4], full[11]);
    // End brackets and end plates keep their part.
    let mut kept = 0;
    for (row, all) in t.rows.iter().zip(&all.rows) {
        if all[6].is_empty() && all[11].is_empty() && all[12].is_empty() && !all[4].is_empty() {
            assert_eq!(row[4], all[4], "{row:?}");
            kept += 1;
        }
    }
    assert!(kept > 0, "an end bracket, end plate or jumper row was checked");
    prj.pages[pi].report.as_mut().unwrap().view.graphic = Some(false);
    let t = page_table(&prj, &an, pi).unwrap();
    assert!(!t.graphic);
    assert_eq!(t.per_page, ROWS_PER_PAGE);
    // Reports without a graphical form stay tables.
    let pi = report_page(&mut prj, ReportKind::DeviceList);
    prj.pages[pi].report.get_or_insert_with(Default::default).view.graphic = Some(true);
    assert!(!page_table(&prj, &an, pi).unwrap().graphic);
}

#[test]
fn a_page_continues_on_following_pages_that_follow_the_rows() {
    let mut prj = demo_project();
    prj.forms.schemes.push(ReportScheme { name: "Short".into(), kind: ReportKind::ConnectionList.into(), form: ReportForm { rows: 3, ..Default::default() } });
    let pi = report_page(&mut prj, ReportKind::ConnectionList);
    prj.pages[pi].report.get_or_insert_with(Default::default).scheme = "Short".into();
    let an = openecraft_analysis::checked_analysis(&prj);
    let rows = an.report(&prj, ReportKind::ConnectionList).unwrap().rows.len();
    assert!(rows > 3);
    assert!(page_table(&prj, &an, pi).unwrap().more > 0);
    let name = continue_page(&mut prj, &an, pi, false).unwrap();
    assert_eq!(name, "R1");
    let pages = report_pages(&prj, Some("R1"));
    assert_eq!(pages.len(), rows.div_ceil(3));
    assert_eq!(prj.pages[pages[0]].name, "R1", "the page keeps its name and place");
    assert_eq!(pages[0], pi);
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(page_table(&prj, &an, pages[0]).unwrap().continued);
    // Fewer rows per page: the block follows with more pages; nothing to do when unchanged.
    assert!(!outdated(&prj, &an));
    assert_eq!(follow(&mut prj, &an), 0);
    prj.forms.schemes[0].form.rows = 2;
    assert!(outdated(&prj, &an), "what follow does next is known without a copy");
    assert_eq!(follow(&mut prj, &an), 1);
    assert_eq!(report_pages(&prj, Some("R1")).len(), rows.div_ceil(2));
    assert!(!outdated(&prj, &an));
    assert_eq!(follow(&mut prj, &an), 0);
    // A page moved elsewhere by the user stays there, with its own view.
    let pages = report_pages(&prj, Some("R1"));
    let moved = prj.pages.remove(pages[0]);
    let moved_name = moved.name.clone();
    prj.pages.insert(0, moved);
    prj.pages[0].report.as_mut().unwrap().view.hidden = vec!["Colour".into()];
    prj.forms.schemes[0].form.rows = 3;
    assert_eq!(follow(&mut prj, &an), 1);
    assert_eq!(prj.pages[0].name, moved_name, "the moved page kept its place");
    assert_eq!(prj.pages[0].report.as_ref().unwrap().view.hidden, ["Colour"], "and its own view");
    assert_eq!(report_pages(&prj, Some("R1")).len(), rows.div_ceil(3));
    // Saved with the project.
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert!(back.report_blocks.iter().any(|b| b.name == "R1" && b.auto));
}

/// The devices of a graphic are found by their full tags only: a shortened one may be the
/// full tag of another device.
#[test]
fn the_pages_of_the_devices_are_by_their_full_tags() {
    let mut prj = demo_project();
    let (pi, ids): (usize, Vec<usize>) = prj.pages.iter().enumerate().filter(|(_, p)| p.kind == PageKind::Schematic).map(|(pi, p)| (pi, p.symbols.iter().enumerate().filter(|(_, s)| !s.tag.is_empty()).map(|(i, _)| i).take(3).collect::<Vec<_>>())).find(|(_, ids)| ids.len() == 3).unwrap();
    for (&i, tag) in ids.iter().zip(["+A-F91", "-F91", "+A-K91"]) {
        prj.pages[pi].symbols[i].tag = tag.into();
    }
    let pages = tag_pages(&prj);
    assert_eq!((pages.get("+A-F91"), pages.get("-F91"), pages.get("+A-K91")), (Some(&pi), Some(&pi), Some(&pi)));
    assert_eq!(pages.get("-K91"), None);
}

/// A block of a report the analysis does not know (a plugin's report, read without its
/// plugins, as by the command line) keeps its pages instead of shrinking to one.
#[test]
fn blocks_of_unknown_reports_keep_their_pages() {
    let mut prj = demo_project();
    prj.forms.schemes.push(ReportScheme { name: "Short".into(), kind: ReportKind::ConnectionList.into(), form: ReportForm { rows: 3, ..Default::default() } });
    let pi = report_page(&mut prj, ReportKind::ConnectionList);
    prj.pages[pi].report.get_or_insert_with(Default::default).scheme = "Short".into();
    let an = openecraft_analysis::checked_analysis(&prj);
    let name = continue_page(&mut prj, &an, pi, false).unwrap();
    let pages = report_pages(&prj, Some(&name)).len();
    assert!(pages > 1);
    let unknown = openecraft_core::analysis::Analysis::build(&prj);
    assert!(unknown.report(&prj, ReportKind::ConnectionList).is_none());
    assert_eq!(follow(&mut prj, &unknown), 0);
    let i = prj.report_blocks.iter().position(|b| b.name == name).unwrap();
    assert_eq!(generate(&mut prj, &unknown, i), Ok(pages));
    assert_eq!(report_pages(&prj, Some(&name)).len(), pages);
}

/// The groups chosen on a page of a block are the block's: every page shows them, the
/// next generate keeps them and the block counts the rows the pages show.
#[test]
fn groups_of_a_block_page_are_the_blocks() {
    let mut prj = demo_project();
    let pi = report_page(&mut prj, ReportKind::ConnectionList);
    let an = openecraft_analysis::checked_analysis(&prj);
    let name = continue_page(&mut prj, &an, pi, false).unwrap();
    let table = an.report(&prj, ReportKind::ConnectionList).unwrap();
    let first = groups(&table, 0).into_iter().find(|g| !g.is_empty()).unwrap();
    set_groups(&mut prj, &an, &name, &first).unwrap();
    let i = prj.report_blocks.iter().position(|b| b.name == name).unwrap();
    assert_eq!(prj.report_blocks[i].groups, first);
    generate(&mut prj, &an, i).unwrap();
    let pages = report_pages(&prj, Some(&name));
    assert!(pages.iter().all(|&p| prj.pages[p].report.as_ref().unwrap().groups == first));
    let rows = table.rows.iter().filter(|r| r[0] == first).count();
    assert_eq!(pages.len(), rows.div_ceil(page_rows(ReportKind::ConnectionList.into(), None, false)).max(1));
    assert!(set_groups(&mut prj, &an, "Nope", "").is_err());
}

/// The table form of the terminal diagram leaves out the columns only its graphic reads,
/// and the page properties do not offer them; a report form naming one shows it.
#[test]
fn the_table_form_leaves_out_the_columns_of_the_graphic() {
    let mut prj = demo_project();
    let pi = report_page(&mut prj, ReportKind::TerminalDiagram);
    prj.pages[pi].report.get_or_insert_with(Default::default).view.graphic = Some(false);
    let an = openecraft_analysis::checked_analysis(&prj);
    let t = page_table(&prj, &an, pi).unwrap();
    assert!(!t.graphic);
    for h in helper_columns(ReportKind::TerminalDiagram) {
        assert!(!t.headers.iter().any(|x| x == h), "{h}: {:?}", t.headers);
    }
    assert!(t.headers.iter().any(|x| x == "External (top)"));
    assert!(t.rows.iter().all(|r| r.len() == t.headers.len()));
    prj.forms.schemes.push(ReportScheme { name: "Kinds".into(), kind: ReportKind::TerminalDiagram.into(), form: ReportForm { columns: vec!["Terminal".into(), "Jumper kind".into()], ..Default::default() } });
    prj.pages[pi].report.as_mut().unwrap().scheme = "Kinds".into();
    let t = page_table(&prj, &an, pi).unwrap();
    assert_eq!(t.headers, ["Terminal", "Jumper kind"]);
}

/// The pages of a block stay together in one section: that of its first page, else the
/// block's own; when fewer pages are wanted, those in the section stay (#831).
#[test]
fn the_pages_of_a_block_stay_together_in_one_section() {
    use openecraft_core::sections;
    let mut prj = demo_project();
    prj.forms.schemes.push(ReportScheme { name: "Short".into(), kind: ReportKind::CableConnections.into(), form: ReportForm { rows: 1, ..Default::default() } });
    let a = sections::add(&mut prj, 0, "Schematic");
    let r = sections::add(&mut prj, 0, "Reports");
    while let Some(i) = (0..prj.pages.len()).find(|&i| sections::of_page(&prj, i) != a) {
        sections::move_page(&mut prj, i, a).unwrap();
    }
    prj.report_blocks.push(ReportBlock { scheme: "Short".into(), ..block("Cables", ReportKind::CableConnections) });
    let an = openecraft_analysis::checked_analysis(&prj);
    let in_order = |prj: &Project, s: u64| {
        let pages = block_pages_of(prj, "Cables");
        let firsts: Vec<usize> = pages.iter().map(|&i| prj.pages[i].report.as_ref().unwrap().first).collect();
        pages.iter().all(|&i| sections::of_page(prj, i) == s) && firsts.is_sorted() && pages.windows(2).all(|w| w[1] == w[0] + 1)
    };
    // -W1 has four cores: four pages in the last section that has pages.
    assert_eq!(generate(&mut prj, &an, 0), Ok(4));
    assert!(in_order(&prj, a));
    // The first page moved into the reports section takes the others with it.
    let first = block_pages_of(&prj, "Cables")[0];
    let id = prj.pages[first].id;
    sections::move_page(&mut prj, first, r).unwrap();
    assert_eq!(generate(&mut prj, &an, 0), Ok(4));
    assert!(in_order(&prj, r));
    let pages = block_pages_of(&prj, "Cables");
    assert_eq!(prj.pages[pages[0]].id, id);
    assert!(pages.iter().all(|&i| prj.pages[i].name.starts_with("2.")), "{:?}", pages.iter().map(|&i| &prj.pages[i].name).collect::<Vec<_>>());
    // Fewer pages: the first page stays, in its section.
    prj.forms.schemes[0].form.rows = 2;
    assert_eq!(generate(&mut prj, &an, 0), Ok(2));
    let pages = block_pages_of(&prj, "Cables");
    assert_eq!(prj.pages[pages[0]].id, id);
    assert!(in_order(&prj, r));
    // A section of the block: its pages go there.
    prj.report_blocks[0].section = a;
    assert_eq!(generate(&mut prj, &an, 0), Ok(2));
    assert!(in_order(&prj, a));
    // A new block with a section starts its pages there, also when the section has none.
    prj.report_blocks.push(ReportBlock { per_group: false, section: r, ..block("Devices", ReportKind::DeviceList) });
    assert_eq!(generate(&mut prj, &an, 1), Ok(1));
    let devices = block_pages_of(&prj, "Devices");
    assert_eq!(sections::of_page(&prj, devices[0]), r);
    assert_eq!(prj.pages[devices[0]].name, "2.1");
    // Saved with the project, with the IDs its blocks have once it is opened.
    prj.settle_report_blocks();
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.report_blocks, prj.report_blocks);
}

/// After an edit of the layout the editor holds an analysis whose cables are not routed yet: what is kept of a report
/// is that of the complete routing.
#[test]
fn a_report_is_not_kept_from_an_interim_routing() {
    let mut prj = demo_project();
    prj.forms.schemes.push(ReportScheme { name: "Short".into(), kind: ReportKind::RoutingList.into(), form: ReportForm { rows: 3, ..Default::default() } });
    prj.report_blocks.push(ReportBlock { per_group: false, scheme: "Short".into(), ..block("Routes", ReportKind::RoutingList) });
    generate_all(&mut prj).unwrap();
    let mut cache = openecraft_core::analysis::QueryDb::default();
    let full = cache.analyse(&prj);
    prj.layout.enclosures[0].items.iter_mut().find(|i| i.tag == "-K1").unwrap().x += 25.0;
    let mut interim = cache.analyse_kept(&prj, &full.routing);
    interim.set_reports(builtin_reports(&prj));
    let done = openecraft_analysis::checked_analysis(&prj);
    let rows = |prj: &Project, an: &openecraft_core::analysis::Analysis| block_pages_of(prj, "Routes").into_iter().map(|i| page_table(prj, an, i).unwrap().rows).collect::<Vec<_>>();
    let wanted = rows(&prj, &done);
    assert!(interim.routes_pending && wanted.len() > 1 && rows(&prj, &interim) != wanted);

    // Generated, alone or by its level: all its pages stay and it is up to date once the routing is there.
    for level in [false, true] {
        let mut made = prj.clone();
        if level {
            generate_at(&mut made, &interim, &BlockLevel::default()).unwrap();
        } else {
            generate(&mut made, &interim, 0).unwrap();
        }
        assert_eq!(rows(&made, &done), wanted);
        assert_eq!(out_of_date_blocks(&made, || openecraft_analysis::checked_analysis(&made)), [Some(false)]);
    }
    let mut frozen = prj.clone();
    set_frozen(&mut frozen, &interim, 0, true).unwrap();
    assert_eq!(rows(&frozen, &interim), wanted);
    // A block that follows the project lost pages to the interim routing: it is frozen with all of them.
    prj.report_blocks[0].auto = true;
    assert_eq!(follow(&mut prj, &interim), 1);
    assert!(block_pages_of(&prj, "Routes").len() < wanted.len());
    set_frozen(&mut prj, &interim, 0, true).unwrap();
    assert_eq!(rows(&prj, &interim), wanted);
    // Output into another project.
    let mut target = Project::default();
    let mut live = frozen.clone();
    set_frozen(&mut live, &done, 0, false).unwrap();
    output_to_project(&live, &interim, &block_pages_of(&live, "Routes"), &mut target).unwrap();
    let output: Vec<_> = target.pages.iter().filter_map(|p| p.report.as_ref()?.frozen.as_ref()).map(|f| f.rows.clone()).collect();
    assert_eq!(output, wanted);
}

#[test]
fn continued_pages_look_like_the_first() {
    let mut prj = demo_project();
    let pi = report_page(&mut prj, ReportKind::ConnectionList);
    let page = &mut prj.pages[pi];
    (page.description, page.frame, page.title_block) = ("Bağlantı listesi".into(), "A3 own".into(), "Own block".into());
    page.report.get_or_insert_with(Default::default).scheme = "Short".into();
    prj.forms.schemes.push(ReportScheme { name: "Short".into(), kind: ReportKind::ConnectionList.into(), form: ReportForm { rows: 3, ..Default::default() } });
    let an = openecraft_analysis::checked_analysis(&prj);
    let name = continue_page(&mut prj, &an, pi, false).unwrap();
    let pages = report_pages(&prj, Some(&name));
    assert!(pages.len() > 1);
    for i in pages {
        let page = &prj.pages[i];
        assert_eq!((page.description.as_str(), page.frame.as_str(), page.title_block.as_str()), ("Bağlantı listesi", "A3 own", "Own block"), "{}", page.name);
    }
}

/// A device list of two rows per page for each name, generated.
fn short_lists(names: &[&str]) -> Project {
    let mut prj = demo_project();
    prj.forms.schemes.push(ReportScheme { name: "Short".into(), kind: ReportKind::DeviceList.into(), form: ReportForm { rows: 2, ..Default::default() } });
    prj.report_blocks = names.iter().map(|name| ReportBlock { per_group: false, scheme: "Short".into(), ..block(name, ReportKind::DeviceList) }).collect();
    generate_all(&mut prj).unwrap();
    prj
}

fn delete_device(prj: &mut Project, tag: &str) {
    prj.pages.iter_mut().for_each(|p| p.symbols.retain(|s| s.tag != tag));
}

#[test]
fn only_blocks_out_of_date_that_may_change_are_generated_again() {
    use openecraft_core::model::protection::Source;
    let mut prj = short_lists(&["Devices", "Frozen", "Locked", "Protected", "Follows"]);
    let an = openecraft_analysis::checked_analysis(&prj);
    set_frozen(&mut prj, &an, 1, true).unwrap();
    let locked = block_pages_of(&prj, "Locked")[0];
    prj.pages[locked].locked = true;
    let protected = block_pages_of(&prj, "Protected")[0];
    let id = prj.pages[protected].id;
    prj.protection.objects.insert(id, Source::Manual);
    prj.report_blocks[4].auto = true;
    let current = prj.clone();
    assert_eq!(regenerate_outdated(&mut prj, openecraft_analysis::checked_analysis), Regenerated::default());
    assert!(prj == current, "nothing is out of date");

    delete_device(&mut prj, "-K1");
    // The protected page would take the other form.
    prj.report_blocks[3].scheme.clear();
    let before = prj.clone();
    let done = regenerate_outdated(&mut prj, openecraft_analysis::checked_analysis);
    assert_eq!(done.blocks, ["Devices"]);
    assert_eq!(done.refused.len(), 2);
    assert!(done.refused[0].contains("Locked") && done.refused[1].contains("Protected"), "{:?}", done.refused);
    let states = out_of_date_blocks(&prj, || openecraft_analysis::checked_analysis(&prj));
    assert_eq!(states[..4], [Some(false), Some(false), Some(true), Some(true)]);
    assert_eq!(prj.report_blocks[1..], before.report_blocks[1..]);
    let pages = |prj: &Project, name: &str| block_pages_of(prj, name).into_iter().map(|i| prj.pages[i].clone()).collect::<Vec<_>>();
    for name in ["Frozen", "Locked", "Protected", "Follows"] {
        assert!(pages(&prj, name) == pages(&before, name), "{name}");
    }
}

#[test]
fn a_block_is_generated_again_in_the_language_of_its_pages() {
    use openecraft_i18n::{with_lang, Lang};
    let mut prj = with_lang(Lang::De, || short_lists(&["Devices"]));
    delete_device(&mut prj, "-K1");
    let done = with_lang(Lang::En, || regenerate_outdated(&mut prj, openecraft_analysis::checked_analysis));
    assert_eq!(done, Regenerated { blocks: vec!["Devices".into()], refused: Vec::new() });
    assert!(prj.report_blocks[0].result.starts_with("de:"), "{}", prj.report_blocks[0].result);
}

/// F14.4: the parts list with a page per manufacturer.
#[test]
fn a_new_page_starts_where_a_column_of_the_form_changes() {
    let pages = |new_page: &[&str], rows: usize, per_group: bool| {
        let mut prj = demo_project();
        let form = ReportForm {
            columns: vec!["Manufacturer".into(), "Part number".into()],
            sort: vec![SortKey { column: "Manufacturer".into(), descending: false }],
            group: "Unit".into(),
            new_page: new_page.iter().map(|c| c.to_string()).collect(),
            hide_sums: true,
            rows,
            ..Default::default()
        };
        prj.forms.schemes.push(ReportScheme { name: "Short".into(), kind: ReportKind::BillOfMaterials.into(), form });
        prj.report_blocks.push(ReportBlock { scheme: "Short".into(), per_group, ..block("Parts", ReportKind::BillOfMaterials) });
        prj.settle_report_blocks();
        generate_all(&mut prj).unwrap();
        let an = openecraft_analysis::checked_analysis(&prj);
        assert_eq!(out_of_date_blocks(&prj, || openecraft_analysis::checked_analysis(&prj)), [Some(false)]);
        block_pages_of(&prj, "Parts").into_iter().map(|pi| page_table(&prj, &an, pi).unwrap().rows).collect::<Vec<_>>()
    };
    let makers = |rows: &[Vec<String>]| rows.iter().map(|r| r[0].clone()).collect::<std::collections::BTreeSet<_>>();
    let one = pages(&["Nowhere"], 500, false);
    assert_eq!(one.len(), 1, "an unknown column starts no page");
    let all = makers(&one[0]);
    assert!(all.len() > 1);
    let apart = pages(&["Manufacturer"], 500, false);
    assert_eq!(apart.len(), all.len(), "a page per manufacturer");
    assert_eq!(apart.concat(), one[0], "every row once");
    let short = pages(&["Manufacturer"], 2, false);
    assert!(short.len() > apart.len() && short.iter().all(|t| t.len() <= 2 && makers(t).len() == 1));
    assert_eq!(short.concat(), one[0]);
    // Within the pages of each group too.
    let grouped = pages(&["Manufacturer"], 500, true);
    assert!(grouped.iter().all(|t| makers(t).len() == 1));
    assert_eq!(grouped.concat().len(), one[0].len());
}

/// The demo with the cores of its cable three a page and that report as a block.
fn with_cables(b: ReportBlock) -> Project {
    let mut prj = demo_project();
    prj.forms.schemes.push(ReportScheme { name: "Short".into(), kind: ReportKind::CableConnections.into(), form: ReportForm { rows: 3, ..Default::default() } });
    prj.report_blocks.push(ReportBlock { name: "Cables".into(), kind: ReportKind::CableConnections.into(), scheme: "Short".into(), ..b });
    prj
}

fn names_of(prj: &Project, block: &str) -> Vec<String> {
    block_pages_of(prj, block).iter().map(|&i| prj.pages[i].name.clone()).collect()
}

#[test]
fn page_descriptions_come_from_the_text_of_the_block() {
    let mut prj = with_cables(ReportBlock { description: "{report}: {group} {Core}, {page}/{pages} {nothing} {".into(), ..Default::default() });
    let generate = |prj: &mut Project| {
        let an = openecraft_analysis::checked_analysis(prj);
        generate(prj, &an, 0).unwrap();
    };
    let texts = |prj: &Project| block_pages_of(prj, "Cables").iter().map(|&i| prj.pages[i].description.clone()).collect::<Vec<_>>();
    generate(&mut prj);
    let an = openecraft_analysis::checked_analysis(&prj);
    let cores: Vec<String> = block_pages_of(&prj, "Cables").iter().map(|&i| page_table(&prj, &an, i).unwrap().rows[0][4].clone()).collect();
    assert_eq!(texts(&prj), [format!("Cable connection diagram: -W1 {}, 1/2 {{nothing}} {{", cores[0]), format!("Cable connection diagram: -W1 {}, 2/2 {{nothing}} {{", cores[1])]);
    // A new text is given to the pages there are; an empty one leaves them.
    prj.report_blocks[0].description = "Cable {group}".into();
    generate(&mut prj);
    assert_eq!(texts(&prj), ["Cable -W1", "Cable -W1"]);
    prj.report_blocks[0].description.clear();
    generate(&mut prj);
    assert_eq!(texts(&prj), ["Cable -W1", "Cable -W1"]);
    // Without groups: the first and the last row of the page.
    prj.report_blocks.push(ReportBlock { per_group: false, description: "{from} – {to}".into(), ..block("Devices", ReportKind::DeviceList) });
    let an = openecraft_analysis::checked_analysis(&prj);
    openecraft_core::report_blocks::generate(&mut prj, &an, 1).unwrap();
    let rows = &an.report(&prj, ReportKind::DeviceList).unwrap().rows;
    assert_eq!(prj.pages[block_pages_of(&prj, "Devices")[0]].description, format!("{} – {}", rows[0][0], rows.last().unwrap()[0]));
}

#[test]
fn page_numbers_count_on_from_the_page_before_the_block() {
    assert_eq!(BlockNumbering { offset: 5, round: 10, ..Default::default() }.next(12), 20);
    assert_eq!((BlockNumbering::default().next(12), BlockNumbering { round: 10, ..Default::default() }.next(40)), (13, 50));
    let numbering = |offset, round, subpages| Some(BlockNumbering { offset, round, subpages, every_group: false });
    let mut prj = with_cables(ReportBlock { numbering: numbering(5, 10, false), ..Default::default() });
    let last = prj.pages.len() - 1;
    prj.pages[last].name = "12".into();
    let run = |prj: &mut Project, n| {
        prj.report_blocks[0].numbering = n;
        let an = openecraft_analysis::checked_analysis(prj);
        generate(prj, &an, 0).unwrap();
        names_of(prj, "Cables")
    };
    assert_eq!(run(&mut prj, numbering(5, 10, false)), ["20", "21"]);
    assert_eq!(run(&mut prj, numbering(5, 10, true)), ["20", "20.1"]);
    assert_eq!(run(&mut prj, numbering(1, 0, false)), ["13", "14"]);
    // Numbers other pages have are passed over; without a numbering the names stay.
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "13", "After the block", PageKind::Schematic));
    assert_eq!(run(&mut prj, numbering(1, 0, false)), ["14", "15"]);
    assert_eq!(run(&mut prj, None), ["14", "15"]);
}

#[test]
fn every_group_can_start_at_a_round_number() {
    let mut prj = demo_project();
    let numbering = Some(BlockNumbering { round: 10, every_group: true, ..Default::default() });
    prj.report_blocks.push(ReportBlock { groups: "-K*,-Q*".into(), numbering, ..block("Devices", ReportKind::DeviceConnections) });
    let an = openecraft_analysis::checked_analysis(&prj);
    generate(&mut prj, &an, 0).unwrap();
    let names = names_of(&prj, "Devices");
    assert!(names.len() > 1, "{names:?}");
    let first: u32 = names[0].parse().unwrap();
    assert!(first.is_multiple_of(10));
    assert_eq!(names, (0..names.len() as u32).map(|i| (first + 10 * i).to_string()).collect::<Vec<_>>());
}

#[test]
fn pages_take_the_structure_of_their_group() {
    let mut prj = demo_project();
    openecraft_core::ops::rename_device(&mut prj, "-X1", "=A1+CAB1-X1");
    let id = prj.new_id();
    prj.report_blocks.push(ReportBlock { id, own_structure: true, function: "DOC".into(), location: "X".into(), ..block("Strips", ReportKind::TerminalDiagram) });
    let an = openecraft_analysis::checked_analysis(&prj);
    generate(&mut prj, &an, 0).unwrap();
    let page = |prj: &Project| {
        let pg = &prj.pages[block_pages_of(prj, "Strips")[0]];
        (pg.function.clone(), pg.location.clone())
    };
    assert_eq!(page(&prj), ("A1".into(), "CAB1".into()));
    // A tag without a structure leaves the pages that of the block.
    openecraft_core::ops::rename_device(&mut prj, "=A1+CAB1-X1", "-X1");
    let an = openecraft_analysis::checked_analysis(&prj);
    generate(&mut prj, &an, 0).unwrap();
    assert_eq!(page(&prj), ("DOC".into(), "X".into()));
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.report_blocks, prj.report_blocks);
}

#[test]
fn changed_page_settings_make_a_block_out_of_date() {
    let mut prj = with_cables(ReportBlock::default());
    let an = openecraft_analysis::checked_analysis(&prj);
    generate(&mut prj, &an, 0).unwrap();
    let stale = |prj: &Project| out_of_date_blocks(prj, || openecraft_analysis::checked_analysis(prj))[0];
    assert_eq!(stale(&prj), Some(false));
    prj.report_blocks[0].numbering = Some(BlockNumbering::default());
    assert_eq!(stale(&prj), Some(true));
    let an = openecraft_analysis::checked_analysis(&prj);
    generate(&mut prj, &an, 0).unwrap();
    assert_eq!(stale(&prj), Some(false));
    // Generated again, nothing changes.
    let before = prj.to_json();
    let an = openecraft_analysis::checked_analysis(&prj);
    generate(&mut prj, &an, 0).unwrap();
    assert_eq!(prj.to_json(), before);
}

/// A parts list of three manufacturers, sorted and summed by the form `form`, as block "Parts".
fn with_parts_list(form: ReportForm) -> Project {
    let mut prj = demo_project();
    for (i, part) in prj.parts.iter_mut().enumerate() {
        part.manufacturer = ["Acme", "Bolt", ""][i % 3].into();
    }
    let kind = ReportId::from(ReportKind::BillOfMaterials);
    prj.forms.schemes.push(ReportScheme { name: "Headings".into(), kind, form });
    prj.report_blocks.push(ReportBlock { per_group: false, scheme: "Headings".into(), ..block("Parts", ReportKind::BillOfMaterials) });
    generate_all(&mut prj).unwrap();
    prj
}

fn tables_of(prj: &Project, name: &str) -> Vec<PageTable> {
    let an = openecraft_analysis::checked_analysis(prj);
    block_pages_of(prj, name).into_iter().map(|i| page_table(prj, &an, i).unwrap()).collect()
}

fn number(cell: &str) -> f64 {
    cell_number(cell).map_or(0.0, |n| n.0)
}

#[test]
fn headings_group_the_rows_with_subtotals_below_them() {
    let form = ReportForm { columns: vec!["Part number".into(), "Qty".into()], totals: vec!["Qty".into()], headings: vec!["Manufacturer".into(), "Unit".into()], subtotals: true, hide_sums: true, rows: 500, ..Default::default() };
    let prj = with_parts_list(form);
    let pages = tables_of(&prj, "Parts");
    let [t] = pages.as_slice() else { panic!("{} pages", pages.len()) };
    assert_eq!((t.marks.len(), t.targets.len()), (t.rows.len(), t.rows.len()));
    let texts = |kind, level| t.rows.iter().zip(&t.marks).filter(|(_, m)| **m == RowMark { kind, level }).map(|(r, _)| r[0].as_str()).collect::<Vec<_>>();
    let outer = texts(RowKind::Heading, 0);
    assert_eq!(outer, ["Manufacturer: –", "Manufacturer: Acme", "Manufacturer: Bolt", "Manufacturer: Generic"].into_iter().filter(|h| outer.contains(h)).collect::<Vec<_>>());
    assert!(outer.len() > 1 && texts(RowKind::Heading, 1).len() >= outer.len());
    assert_eq!(texts(RowKind::Sum, 0).iter().map(|s| s.replace("Total ", "Manufacturer: ")).collect::<Vec<_>>(), outer);
    // The subtotals of each level add up to the total, as the rows do.
    let sum = |kind, level| t.rows.iter().zip(&t.marks).filter(|(_, m)| **m == RowMark { kind, level }).map(|(r, _)| number(&r[1])).sum::<f64>();
    let total = number(&t.totals[1]);
    assert!(total > 0.0);
    for s in [sum(RowKind::Row, 0), sum(RowKind::Sum, 0), sum(RowKind::Sum, 1)] {
        assert!((s - total).abs() < 0.01, "{s} {total}");
    }
    let svg = page_svg(&prj, block_pages_of(&prj, "Parts")[0]);
    assert!(svg.contains(">Manufacturer: Acme<") && svg.contains(">Total Acme<"));
}

#[test]
fn sums_are_carried_over_and_headings_repeated_on_the_next_page() {
    let form = ReportForm { columns: vec!["Part number".into(), "Qty".into()], totals: vec!["Qty".into()], headings: vec!["Manufacturer".into()], carry: true, hide_sums: true, rows: 4, ..Default::default() };
    let prj = with_parts_list(form);
    let pages = tables_of(&prj, "Parts");
    assert!(pages.len() > 2);
    let mut so_far = 0.0;
    let mut rows = 0;
    for (i, t) in pages.iter().enumerate() {
        let brought = (i > 0).then(|| &t.rows[0]);
        if let Some(b) = brought {
            assert_eq!((b[0].as_str(), t.marks[0].kind), ("Brought forward", RowKind::Sum));
            assert!((number(&b[1]) - so_far).abs() < 0.01);
        }
        assert_eq!(t.marks[usize::from(i > 0)].kind, RowKind::Heading, "every page starts with its heading");
        assert_eq!(t.marks.last().unwrap().kind, RowKind::Row, "no heading alone at the end");
        let own: Vec<_> = t.rows.iter().zip(&t.marks).filter(|(_, m)| m.kind == RowKind::Row).map(|(r, _)| number(&r[1])).collect();
        so_far += own.iter().sum::<f64>();
        rows += own.len();
        assert_eq!(t.totals[0], if i + 1 == pages.len() { "Total" } else { "Carried forward" });
        assert!((number(&t.totals[1]) - so_far).abs() < 0.01);
    }
    let an = openecraft_analysis::checked_analysis(&prj);
    let report = an.report(&prj, ReportKind::BillOfMaterials).unwrap();
    assert_eq!(rows, report.rows.len() - report.sum_rows, "every row once");
}

/// Wherever the pages end, also right before the sums of a heading: every page starts below its headings, and the total
/// stands on the last one alone.
#[test]
fn a_page_that_starts_with_subtotals_has_their_headings() {
    for rows in 2..8 {
        let form = ReportForm { columns: vec!["Part number".into(), "Qty".into()], totals: vec!["Qty".into()], headings: vec!["Manufacturer".into(), "Unit".into()], subtotals: true, hide_sums: true, rows, ..Default::default() };
        let pages = tables_of(&with_parts_list(form), "Parts");
        assert!(pages.len() > 1);
        for (i, t) in pages.iter().enumerate() {
            let last = i + 1 == pages.len();
            assert_eq!(t.marks[0], RowMark { kind: RowKind::Heading, level: 0 }, "{rows} rows, page {i}");
            assert_eq!((t.totals.is_empty(), t.continued), (!last, !last), "{rows} rows, page {i}");
        }
    }
}

#[test]
fn a_form_without_headings_and_carry_draws_the_pages_as_before() {
    let prj = with_parts_list(ReportForm { rows: 5, ..Default::default() });
    let pages = tables_of(&prj, "Parts");
    assert!(pages.len() > 1 && pages.iter().all(|t| t.marks.is_empty()));
    assert!(pages[..pages.len() - 1].iter().all(|t| t.rows.len() == 5 && t.totals.is_empty() && t.continued));
}

/// F14.4 and F14.5: a page per manufacturer, each below its heading.
#[test]
fn a_new_page_takes_the_heading_of_its_rows_with_it() {
    let form = ReportForm {
        columns: vec!["Part number".into(), "Qty".into()],
        totals: vec!["Qty".into()],
        headings: vec!["Manufacturer".into()],
        new_page: vec!["Manufacturer".into()],
        subtotals: true,
        hide_sums: true,
        rows: 500,
        ..Default::default()
    };
    let pages = tables_of(&with_parts_list(form), "Parts");
    assert!(pages.len() > 1);
    for t in &pages {
        assert_eq!((t.marks[0].kind, t.marks.last().unwrap().kind), (RowKind::Heading, RowKind::Sum));
        assert_eq!(t.marks.iter().filter(|m| m.kind == RowKind::Heading).count(), 1);
    }
}

#[test]
fn of_two_blocks_with_conditions_only_the_one_that_applies_has_pages() {
    let mut prj = demo_project();
    prj.info.name = "Line 1".into();
    for (name, line) in [("One", "Line 1"), ("Two", "Line 2")] {
        prj.report_blocks.push(ReportBlock { per_group: false, condition: format!("project.name = \"{line}\""), ..block(name, ReportKind::DeviceList) });
    }
    let pages = |prj: &Project| (report_pages(prj, Some("One")).len(), report_pages(prj, Some("Two")).len());
    assert_eq!(generate_all(&mut prj).unwrap(), 1);
    assert_eq!(pages(&prj), (1, 0));
    // Another project: the block that applied is out of date and loses its pages.
    prj.info.name = "Line 2".into();
    assert_eq!(out_of_date_blocks(&prj, || openecraft_analysis::checked_analysis(&prj)), [Some(true), Some(true)]);
    assert_eq!(generate_all(&mut prj).unwrap(), 1);
    assert_eq!(pages(&prj), (0, 1));
    assert_eq!(out_of_date_blocks(&prj, || openecraft_analysis::checked_analysis(&prj)), [Some(false), Some(false)]);
    // One that fails says so and keeps the pages there are.
    prj.report_blocks[1].condition = "project.name = ".into();
    assert!(applies(&prj, &prj.report_blocks[1]).unwrap_err().contains("Two"));
    assert!(generate_all(&mut prj).is_err());
    assert_eq!(pages(&prj), (0, 1));
}
