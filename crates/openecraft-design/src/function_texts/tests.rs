use super::*;
use crate::geom::p;

/// The coil and a contact of -K1 on two pages, a further placement of the contact, a second contact on the second page and -K2.
fn project() -> (Project, [u64; 5]) {
    let mut prj = Project::new_default();
    let mut page = prj.pages[0].clone();
    page.id = prj.new_id();
    page.name = "2".into();
    prj.pages.push(page);
    let ids = [(); 5].map(|()| prj.new_id());
    let s = |i: usize, sym: &str, tag: &str, text: &str| SymbolInst { id: ids[i], sym: sym.into(), tag: tag.into(), function_text: text.into(), pos: p(60.0, 60.0), ..Default::default() };
    prj.pages[0].symbols.push(s(0, "coil", "-K1", "Pump on"));
    prj.pages[1].symbols.push(SymbolInst { pins: vec!["13".into(), "14".into()], ..s(1, "no", "-K1", "pump ON") });
    prj.pages[0].symbols.push(SymbolInst { function: ids[1], pos: p(90.0, 60.0), ..s(2, "no", "-K1", "") });
    prj.pages[1].symbols.push(SymbolInst { pos: p(120.0, 60.0), ..s(3, "no", "-K1", "") });
    prj.pages[1].symbols.push(s(4, "coil", "-K2", "Fan"));
    (prj, ids)
}

fn texts(prj: &Project, tag: &str) -> Vec<(u64, String)> {
    of_device(prj, tag).into_iter().map(|r| (r.id, r.text)).collect()
}

#[test]
fn every_function_of_the_device_has_a_row() {
    let (prj, ids) = project();
    let rows = of_device(&prj, "-K1");
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [ids[0], ids[1], ids[3]], "a further placement shows the text of its function");
    assert_eq!(rows[0].representation, "multi_line");
    assert!(rows[1].position.contains("/2."), "{:?}", rows[1].position);
    assert_eq!(rows[1].pins, ["13", "14"]);
    assert!(rows.iter().all(|r| !r.definition.is_empty() && !r.released));
    assert!(of_device(&prj, "-K9").is_empty());
}

#[test]
fn one_text_goes_to_all_functions() {
    let (mut prj, ids) = project();
    assert_eq!(set_all(&mut prj, "-K1", "Pump on").unwrap(), (vec![ids[1], ids[3]], vec![]));
    assert!(texts(&prj, "-K1").iter().all(|t| t.1 == "Pump on"));
    assert_eq!(texts(&prj, "-K2"), [(ids[4], "Fan".to_string())]);
}

#[test]
fn a_released_page_keeps_the_texts_it_shows() {
    let (mut prj, ids) = project();
    // The first page shows the contact too, by its further placement.
    prj.pages[0].locked = true;
    assert_eq!(of_device(&prj, "-K1").iter().map(|r| r.released).collect::<Vec<_>>(), [true, true, false]);
    let before = prj.to_json();
    assert!(set(&mut prj, "-K1", &[(ids[3], "a".into()), (ids[1], "b".into())]).is_err());
    assert_eq!(prj.to_json(), before, "nothing is changed by a refused call");
    // The text it has already is no change of it.
    assert_eq!(set(&mut prj, "-K1", &[(ids[0], "Pump on".into())]).unwrap(), Vec::<u64>::new());
    assert_eq!(set_all(&mut prj, "-K1", "New").unwrap(), (vec![ids[3]], vec![ids[0], ids[1]]));
}

#[test]
fn only_functions_of_the_device_are_taken() {
    let (mut prj, ids) = project();
    for id in [ids[2], ids[4], 9999] {
        assert!(set(&mut prj, "-K1", &[(id, "x".into())]).is_err(), "{id}");
    }
}
