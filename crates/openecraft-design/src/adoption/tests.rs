use super::*;
use crate::geom::{p, P};
use crate::ops::{new_symbol, PlaceCtx};
use crate::routing::move_selection;

/// Rows of the strips `-X1` (y 40) and `-X2` (y 120) and of the coils `-K1` (y 200) and `-K2`
/// (y 260), each at the left of the page, which searches to the left.
fn rows() -> Project {
    let mut prj = Project::default();
    for (sym, tag, label, y) in [("term", "-X1", "1", 40.0), ("term", "-X2", "1", 120.0), ("coil", "-K1", "", 200.0), ("coil", "-K2", "", 260.0)] {
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), label: label.into(), pos: p(40.0, y), ..Default::default() });
    }
    crate::settings::set(&mut prj, crate::settings::SEARCH_DIRECTION, "Left").unwrap();
    prj
}

fn place(prj: &mut Project, sym: &str, at: P) -> u64 {
    let def = prj.symbol(sym).unwrap();
    let s = new_symbol(prj, 0, &PlaceCtx::default(), &def, at, 0, false);
    let id = s.id;
    prj.pages[0].symbols.push(s);
    id
}

fn shift(prj: &mut Project, ids: &[u64], d: P) -> Vec<u64> {
    let sel = ids.iter().copied().collect();
    move_selection(prj, 0, &sel, d);
    after_move(prj, 0, &sel)
}

fn sym(prj: &Project, id: u64) -> &SymbolInst {
    prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap()
}

fn shown(prj: &Project, id: u64) -> (&str, &str, bool) {
    let s = sym(prj, id);
    (&s.tag, &s.label, s.adopted)
}

#[test]
fn a_moved_terminal_adopts_the_strip_of_its_new_row_and_a_typed_tag_stays() {
    let mut prj = rows();
    let id = place(&mut prj, "term", p(80.0, 40.0));
    assert_eq!(shown(&prj, id), ("-X1", "2", true));
    assert_eq!(shift(&mut prj, &[id], p(0.0, 80.0)), [id]);
    assert_eq!(shown(&prj, id), ("-X2", "2", true), "its number is free there");
    // Where no terminal lies to the left it keeps what it has.
    assert!(shift(&mut prj, &[id], p(0.0, 40.0)).is_empty());
    assert_eq!(shown(&prj, id), ("-X2", "2", true));
    placement_ops::retag(&mut prj, id, "-X7").unwrap();
    assert!(shift(&mut prj, &[id], p(0.0, -120.0)).is_empty());
    assert_eq!(shown(&prj, id), ("-X7", "2", false), "a typed tag is its own");
    assert!(adopt_tag(&mut prj, id).unwrap());
    assert_eq!(shown(&prj, id), ("-X1", "2", true));
}

#[test]
fn a_row_moved_together_adopts_one_after_the_other_and_takes_free_numbers() {
    let mut prj = rows();
    let ids: Vec<u64> = [80.0, 120.0, 160.0].map(|x| place(&mut prj, "term", p(x, 40.0))).into();
    let taken = place(&mut prj, "term", p(240.0, 120.0));
    assert_eq!(shown(&prj, taken), ("-X2", "2", true));
    assert_eq!(shift(&mut prj, &ids, p(0.0, 80.0)), ids);
    assert!(ids.iter().all(|id| shown(&prj, *id).0 == "-X2" && sym(&prj, *id).adopted));
    let numbers: BTreeSet<&str> = prj.pages[0].symbols.iter().filter(|s| s.tag == "-X2").map(|s| s.label.as_str()).collect();
    assert_eq!(numbers.len(), 5, "no number is there twice: {numbers:?}");
}

#[test]
fn a_moved_contact_adopts_the_coil_and_free_contact_numbers() {
    let mut prj = rows();
    let there = place(&mut prj, "no", p(160.0, 260.0));
    let id = place(&mut prj, "no", p(80.0, 200.0));
    assert_eq!((shown(&prj, id).0, sym(&prj, id).pins == sym(&prj, there).pins), ("-K1", true));
    assert_eq!(shift(&mut prj, &[id], p(0.0, 60.0)), [id]);
    assert_eq!(shown(&prj, id).0, "-K2");
    assert_ne!(sym(&prj, id).pins, sym(&prj, there).pins);
    // The coil itself has a tag of its own.
    let coil = prj.pages[0].symbols.iter().find(|s| s.tag == "-K1").unwrap().id;
    assert!(adopt_tag(&mut prj, coil).is_err());
}

/// The address of a PLC point belongs to its card: moved beside another card it stays what it is.
#[test]
fn a_moved_plc_point_keeps_its_card_and_address() {
    let mut prj = rows();
    for (tag, y) in [("-A1", 320.0), ("-A2", 380.0)] {
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: "plc_in".into(), tag: tag.into(), label: "I0.0".into(), pos: p(40.0, y), ..Default::default() });
    }
    let id = place(&mut prj, "plc_in", p(80.0, 320.0));
    let before = sym(&prj, id).clone();
    assert_eq!((before.tag.as_str(), before.adopted), ("-A1", false));
    assert!(shift(&mut prj, &[id], p(0.0, 60.0)).is_empty() && adopt_tag(&mut prj, id).is_err());
    assert_eq!((&sym(&prj, id).tag, &sym(&prj, id).label), (&before.tag, &before.label));
}

#[test]
fn nothing_is_adopted_without_a_direction_or_on_a_released_page() {
    let mut prj = rows();
    let id = place(&mut prj, "term", p(80.0, 40.0));
    prj.pages[0].locked = true;
    let before = prj.clone();
    assert!(adopt_tag(&mut prj, id).is_err());
    assert_eq!(prj, before);
    prj.pages[0].locked = false;
    crate::settings::set(&mut prj, crate::settings::SEARCH_DIRECTION, "").unwrap();
    assert!(shift(&mut prj, &[id], p(0.0, 80.0)).is_empty() && adopt_tag(&mut prj, id).is_err());
    assert_eq!(shown(&prj, id), ("-X1", "2", true));
}

#[test]
fn a_renamed_strip_keeps_the_mark_and_a_file_keeps_it_too() {
    let mut prj = rows();
    let id = place(&mut prj, "term", p(80.0, 40.0));
    prj.sync_device_ids();
    ops::rename_device(&mut prj, "-X1", "-X5");
    assert_eq!(shown(&prj, id), ("-X5", "2", true));
    let text = serde_json::to_string(sym(&prj, id)).unwrap();
    assert!(serde_json::from_str::<SymbolInst>(&text).unwrap().adopted);
    assert!(!serde_json::to_string(&prj.pages[0].symbols[0]).unwrap().contains("adopted"));
}

fn device_box(prj: &mut Project, tag: &str, a: P, b: P) -> u64 {
    device_boxes::add_box(prj, 0, a, b, tag, "").unwrap()
}

#[test]
fn a_function_in_a_box_adopts_only_from_the_same_box_and_then_from_the_box() {
    let mut prj = rows();
    device_box(&mut prj, "-A1", p(100.0, 20.0), p(200.0, 60.0));
    let id = place(&mut prj, "term", p(180.0, 40.0));
    assert_eq!(shown(&prj, id).0, "-A1", "not -X1, which lies outside");
    let inside = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id: inside, sym: "term".into(), tag: "-X8".into(), label: "1".into(), pos: p(120.0, 40.0), ..Default::default() });
    assert!(adopt_tag(&mut prj, id).unwrap());
    assert_eq!(shown(&prj, id).0, "-X8");
    // From outside, a function in the box counts.
    let out = place(&mut prj, "term", p(240.0, 40.0));
    assert_eq!(shown(&prj, out).0, "-X8");
    // Moved out of the box: the row outside counts again.
    assert_eq!(shift(&mut prj, &[id], p(-100.0, 0.0)), [id]);
    assert_eq!(shown(&prj, id).0, "-X1");
}

#[test]
fn a_function_looks_across_the_direction_of_its_page_or_only_at_boxes() {
    let mut prj = rows();
    let above = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id: above, sym: "term".into(), tag: "-X9".into(), label: "1".into(), pos: p(80.0, 80.0), ..Default::default() });
    let id = place(&mut prj, "term", p(80.0, 120.0));
    assert_eq!(shown(&prj, id).0, "-X2");
    let set = |prj: &mut Project, value: &str| {
        let s = prj.pages[0].symbols.iter_mut().find(|s| s.id == id).unwrap();
        s.values.insert(ops::FUNCTION_SEARCH_DIRECTION.into(), value.into());
    };
    set(&mut prj, "Across");
    assert!(adopt_tag(&mut prj, id).unwrap());
    assert_eq!(shown(&prj, id).0, "-X9", "above it, not left of it");
    set(&mut prj, "Boxes only");
    assert!(adopt_tag(&mut prj, id).is_err() && finds_none(&prj, 0, sym(&prj, id)));
    // Boxes need no search direction of the page.
    crate::settings::set(&mut prj, crate::settings::SEARCH_DIRECTION, "").unwrap();
    device_box(&mut prj, "-A1", p(60.0, 100.0), p(100.0, 140.0));
    assert!(adopt_tag(&mut prj, id).unwrap());
    assert_eq!(shown(&prj, id).0, "-A1");
}

#[test]
fn kept_tags_stay_where_they_are_not_those_to_adopt() {
    let mut prj = rows();
    let (id, other) = (place(&mut prj, "term", p(80.0, 40.0)), place(&mut prj, "term", p(120.0, 40.0)));
    let sel = BTreeSet::from([id]);
    move_selection(&mut prj, 0, &sel, p(0.0, 80.0));
    keep_tags(&mut prj, 0, &sel);
    assert_eq!(shown(&prj, id), ("-X1", "2", false), "it is its own now");
    // In its own row nothing is kept against anything.
    let sel = BTreeSet::from([other]);
    move_selection(&mut prj, 0, &sel, p(40.0, 0.0));
    keep_tags(&mut prj, 0, &sel);
    assert!(sym(&prj, other).adopted);
}

#[test]
fn the_check_names_functions_without_a_neighbour_or_with_another_one() {
    let mut prj = rows();
    let id = place(&mut prj, "term", p(80.0, 40.0));
    assert!(problems(&prj).is_empty());
    shift(&mut prj, &[id], p(0.0, 120.0));
    let found = problems(&prj);
    assert_eq!((found.len(), found[0].target, found[0].severity), (1, Some((0, id)), Severity::Warning));
    shift(&mut prj, &[id], p(0.0, -120.0));
    let first = prj.pages[0].symbols[0].id;
    placement_ops::retag(&mut prj, first, "-X6").unwrap();
    assert!(problems(&prj)[0].message().contains("-X6"));
}
