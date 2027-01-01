use openecraft_core::text::*;

use openecraft_core::geom::p;
use openecraft_core::model::{Project, SymbolInst, TextItem};

#[test]
fn path_function_text_applies_to_the_functions_of_its_column() {
    let mut prj = Project::default();
    let frame = openecraft_core::frame::of_page(&prj, 0);
    let (c0, c1) = (frame.area().min.x + 2.0, frame.area().min.x + frame.column_width() + 2.0);
    let page = &mut prj.pages[0];
    page.texts.push(TextItem { id: 10, pos: p(c0, 40.0), text: "Pump 1".into(), path_function: true, ..Default::default() });
    page.texts.push(TextItem { id: 11, pos: p(c1, 40.0), text: "ignored".into(), ..Default::default() });
    page.symbols.push(SymbolInst { id: 1, sym: "coil".into(), pos: p(c0, 100.0), tag: "-K1".into(), ..Default::default() });
    page.symbols.push(SymbolInst { id: 2, sym: "coil".into(), pos: p(c0, 160.0), tag: "-K2".into(), function_text: "own".into(), ..Default::default() });
    page.symbols.push(SymbolInst { id: 3, sym: "coil".into(), pos: p(c1, 100.0), tag: "-K3".into(), ..Default::default() });
    let s = |id: u64| prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
    assert_eq!(function_text(&prj, 0, s(1)), "Pump 1");
    assert_eq!(function_text(&prj, 0, s(2)), "own", "an own function text wins");
    assert_eq!(function_text(&prj, 0, s(3)), "", "a plain text in the next column is no path function text");
    assert_eq!(path_text(&prj, 0, p(c0, 200.0), PathSearch::Column).map(|t| t.id), Some(10));
    assert!(path_text(&prj, 1, p(c0, 200.0), PathSearch::Column).is_none(), "no such page");

    // The reports take it over.
    let an = openecraft_analysis::builtin_analysis(&prj);
    let table = an.report(&prj, openecraft_core::model::ReportKind::DeviceList).unwrap();
    let col = table.header_texts().iter().position(|h| *h == "Function text").unwrap();
    let row = |tag: &str| table.rows.iter().find(|r| r[0] == tag).map(|r| r[col].clone()).unwrap();
    assert_eq!(row("-K1"), "Pump 1");
    assert_eq!(row("-K2"), "own");
}

/// A page with path function texts at the top and the bottom of a column and functions between them.
fn column_of_texts() -> Project {
    let mut prj = Project::default();
    let frame = openecraft_core::frame::of_page(&prj, 0);
    let (x, y) = (frame.area().min.x + 2.0, |row: f32| frame.area().min.y + frame.row_height() * row);
    let text = |id, row, text: &str| TextItem { id, pos: p(x, y(row)), text: text.into(), path_function: true, ..Default::default() };
    let symbol = |id, sym: &str, row, tag: &str| SymbolInst { id, sym: sym.into(), pos: p(x, y(row)), tag: tag.into(), ..Default::default() };
    let page = &mut prj.pages[0];
    page.texts.extend([text(10, 0.2, "Top"), text(11, 1.2, "Middle"), text(12, 3.2, "Bottom")]);
    page.symbols.extend([symbol(1, "coil", 1.5, "-K1"), symbol(2, "term", 1.6, "-X1"), symbol(3, "coil", 2.5, "-K2")]);
    prj
}

fn text_of(prj: &Project, id: u64) -> &str {
    function_text(prj, 0, prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap())
}

#[test]
fn the_setting_says_which_path_function_text_counts() {
    use openecraft_core::settings::{set, PATH_TEXT, PATH_TEXT_TERMINALS};
    let mut prj = column_of_texts();
    let all = |prj: &Project| [1, 2, 3].map(|id| text_of(prj, id).to_string());
    assert_eq!(all(&prj), ["Top", "Top", "Top"], "without a setting the first of the column");
    for (key, texts) in [("field", ["Middle", "Middle", ""]), ("above", ["Middle", "Middle", "Middle"]), ("below", ["Bottom", "Bottom", "Bottom"]), ("off", ["", "", ""]), ("column", ["Top", "Top", "Top"])] {
        set(&mut prj, PATH_TEXT, key).unwrap();
        assert_eq!(all(&prj), texts, "{key}");
    }
    // A rule of its own gives a terminal another text.
    set(&mut prj, PATH_TEXT, "field").unwrap();
    set(&mut prj, PATH_TEXT_TERMINALS, "below").unwrap();
    assert_eq!(all(&prj), ["Middle", "Bottom", ""]);
    set(&mut prj, PATH_TEXT_TERMINALS, "").unwrap();
    assert_eq!(all(&prj), ["Middle", "Middle", ""]);
    assert!(set(&mut prj, PATH_TEXT, "sideways").is_err());
}

#[test]
fn the_terminal_diagram_shows_the_path_function_text_of_the_setting() {
    use openecraft_core::settings::{set, PATH_TEXT, PATH_TEXT_TERMINALS};
    let mut prj = column_of_texts();
    prj.pages[0].symbols[1].label = "1".into();
    let shows = |prj: &Project, text: &str| {
        let table = openecraft_analysis::builtin_analysis(prj).report(prj, openecraft_core::model::ReportKind::TerminalDiagram).unwrap();
        table.rows.iter().any(|r| r.iter().any(|cell| cell == text))
    };
    assert!(shows(&prj, "Top"));
    set(&mut prj, PATH_TEXT, "field").unwrap();
    assert!(shows(&prj, "Middle") && !shows(&prj, "Top"));
    set(&mut prj, PATH_TEXT_TERMINALS, "below").unwrap();
    assert!(shows(&prj, "Bottom") && !shows(&prj, "Middle"));
}

#[test]
fn a_path_function_text_follows_a_moved_function() {
    let mut prj = column_of_texts();
    openecraft_core::settings::set(&mut prj, openecraft_core::settings::PATH_TEXT, "field").unwrap();
    let row = openecraft_core::frame::of_page(&prj, 0).row_height();
    prj.pages[0].symbols[2].pos.y += row;
    assert_eq!(text_of(&prj, 3), "Bottom");
    prj.pages[0].texts.pop();
    assert_eq!(text_of(&prj, 3), "");
}

#[test]
fn every_rule_and_kind_has_a_setting() {
    for s in PathSearch::ALL {
        assert_eq!(PathSearch::from_key(s.key()), Some(s));
    }
    for k in PathKind::ALL {
        assert!(openecraft_core::settings::def(k.setting()).is_some(), "{k:?}");
    }
}
