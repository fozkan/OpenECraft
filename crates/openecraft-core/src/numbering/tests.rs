use super::*;
use crate::geom::p;
use crate::model::{Page, PageKind, SymbolInst};

/// Two pages; coils and contacts placed out of order.
fn project() -> Project {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "Second", PageKind::Schematic));
    let frame = crate::frame::of_page(&prj, 0);
    let col = |c: usize| frame.area().min.x + frame.column_width() * c as f32 + 8.0;
    let add = |prj: &mut Project, page: usize, sym: &str, tag: &str, x: f32, y: f32| {
        let id = prj.new_id();
        prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), pos: p(x, y), tag: tag.into(), ..Default::default() });
    };
    add(&mut prj, 0, "coil", "-K7", col(3), 100.0);
    add(&mut prj, 0, "coil", "-K3", col(1), 100.0);
    add(&mut prj, 0, "no", "-K3", col(5), 60.0);
    add(&mut prj, 1, "coil", "-K1", col(0), 100.0);
    add(&mut prj, 0, "coil", "=A2-K9", col(2), 100.0);
    add(&mut prj, 0, "term", "-X4", col(4), 140.0);
    prj.pages[0].symbols.last_mut().unwrap().label = "1".into();
    prj.devices.insert("-K3".into(), crate::model::DeviceData { description: "Pump".into(), ..Default::default() });
    prj
}

fn tags(prj: &Project) -> Vec<String> {
    let mut v: Vec<String> = prj.pages.iter().flat_map(|pg| pg.symbols.iter().map(|s| s.tag.clone())).collect();
    v.sort();
    v.dedup();
    v
}

#[test]
fn letters_of_device_names() {
    assert_eq!(letters_of("-K12").as_deref(), Some("K"));
    assert_eq!(letters_of("-KF3").as_deref(), Some("KF"));
    assert_eq!(letters_of("-1CR2").as_deref(), Some("CR"));
    assert_eq!(letters_of("-12"), None);
    // Page first on a page with a sub-page (#2808).
    assert_eq!(letters_of("-2.12F").as_deref(), Some("F"));
    assert_eq!(letters_of("-2.1.12CR3").as_deref(), Some("CR"));
    assert_eq!(letters_of("-2.12"), None);
    assert_eq!(letters_of("-.F1"), None);
}

#[test]
fn a_second_run_numbers_tags_that_begin_with_a_sub_page() {
    // Issue #2808: `-2.13K` had no letters for the next run, which left it as it was.
    let mut prj = project();
    prj.pages[0].name = "2.1".into();
    let by_page = DeviceNumbering { format: "page & column & letter".into(), ..Default::default() };
    renumber_devices(&mut prj, &by_page);
    assert!(tags(&prj).iter().any(|t| t.starts_with("-2.1") && t.ends_with('K')), "{:?}", tags(&prj));
    assert_eq!(renumber_devices(&mut prj, &by_page), []);
    renumber_devices(&mut prj, &DeviceNumbering::default());
    assert_eq!(tags(&prj), ["-K1", "-K2", "-K3", "-X4", "=A2-K1"]);
}

#[test]
fn devices_are_numbered_in_schematic_order_per_structure() {
    let mut prj = project();
    let renamed = renumber_devices(&mut prj, &DeviceNumbering::default());
    // -K3 (column 1) comes before -K7 (column 3) on page 1, -K1 on page 2 is last;
    // =A2-K9 is counted in its own structure.
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(renamed, [pair("-K3", "-K1"), pair("=A2-K9", "=A2-K1"), pair("-K7", "-K2"), pair("-K1", "-K3")]);
    assert_eq!(tags(&prj), ["-K1", "-K2", "-K3", "-X4", "=A2-K1"]);
    // The contact moved with its coil, and so did the device data.
    let contact = prj.pages[0].symbols.iter().find(|s| s.sym == "no").unwrap();
    assert_eq!(contact.tag, "-K1");
    assert_eq!(prj.devices["-K1"].description, "Pump");
    assert!(!prj.devices.contains_key("-K3"));
    // Terminal strips keep their tags unless asked.
    assert_eq!(renumber_devices(&mut prj, &DeviceNumbering::default()), []);
    let all = DeviceNumbering { skip_terminals: false, ..Default::default() };
    assert_eq!(renumber_devices(&mut prj, &all), [("-X4".to_string(), "-X1".to_string())]);
}

/// #2668: the gaps close in the order the sheet is read, also where a row does not stand exactly on one line.
#[test]
fn devices_are_numbered_row_by_row() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "Second", PageKind::Schematic));
    let frame = crate::frame::of_page(&prj, 0);
    let (min, w, h) = (frame.area().min, frame.column_width(), frame.row_height());
    for (tag, page, column, row, off) in [("-F9", 1, 0., 0., 0.), ("-F7", 0, 1., 2., 0.), ("-F5", 0, 3., 0., 0.), ("-F3", 0, 1., 0., 4.), ("-F1", 0, 3., 2., -4.)] {
        let (id, pos) = (prj.new_id(), p(min.x + w * (column + 0.5), min.y + h * (row + 0.5) + off));
        prj.pages[page].symbols.push(SymbolInst { id, sym: "coil".into(), pos, tag: tag.into(), ..Default::default() });
    }
    let order = |by_rows: bool| {
        let mut v = plan_devices(&prj, &DeviceNumbering { by_rows, start: 11, ..Default::default() });
        v.sort_by(|a, b| a.1.cmp(&b.1));
        v.into_iter().map(|(old, _)| old).collect::<Vec<_>>()
    };
    assert_eq!(order(true), ["-F3", "-F5", "-F7", "-F1", "-F9"]);
    assert_eq!(order(false), ["-F3", "-F7", "-F5", "-F1", "-F9"]);
}

#[test]
fn formats_scope_letters_and_released_pages() {
    let mut prj = project();
    let col_format = DeviceNumbering { format: "letter & page & column".into(), ..Default::default() };
    let plan = plan_devices(&prj, &col_format);
    assert!(plan.contains(&("-K3".into(), "-K12".into())), "{plan:?}");
    assert!(plan.contains(&("-K1".into(), "-K21".into())), "{plan:?}");

    let nfpa = DeviceNumbering { format: "page & column & letter".into(), ..Default::default() };
    assert!(plan_devices(&prj, &nfpa).contains(&("-K7".into(), "-14K".into())));

    let start = DeviceNumbering { start: 10, step: 5, pages: vec![0], ..Default::default() };
    let plan = plan_devices(&prj, &start);
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(plan, [pair("-K3", "-K10"), pair("=A2-K9", "=A2-K10"), pair("-K7", "-K15")]);

    let only_q = DeviceNumbering { letters: vec!["Q".into()], ..Default::default() };
    assert!(plan_devices(&prj, &only_q).is_empty());

    // Two devices in one column without a counter: the second gets a suffix.
    let id = prj.new_id();
    let x = prj.pages[0].symbols.iter().find(|s| s.tag == "-K3").unwrap().pos.x;
    prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), pos: p(x, 200.0), tag: "-K8".into(), ..Default::default() });
    let plan = plan_devices(&prj, &col_format);
    assert!(plan.contains(&("-K8".into(), "-K12.2".into())), "{plan:?}");

    prj.pages[1].locked = true;
    assert!(!plan_devices(&prj, &DeviceNumbering::default()).iter().any(|(old, _)| old == "-K1"), "devices on released pages keep their tag");
}

#[test]
fn pages_are_renumbered_with_subpages_and_structures() {
    let mut prj = Project::default();
    for name in ["7", "7.a", "9", "10"] {
        let id = prj.new_id();
        prj.pages.push(Page::new(id, name, "", PageKind::Schematic));
    }
    prj.pages[4].function = "A2".into();
    assert_eq!(renumber_pages(&mut prj, &PageNumbering::default()), 4);
    let names: Vec<&str> = prj.pages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["1", "2", "2.a", "3", "4"]);

    let opts = PageNumbering { start: 10, step: 10, per_structure: true, subpages: false, ..Default::default() };
    renumber_pages(&mut prj, &opts);
    let names: Vec<&str> = prj.pages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["10", "20", "30", "40", "10"]);

    prj.pages[0].locked = true;
    let plan = plan_pages(&prj, &PageNumbering { pages: vec![0, 1], ..Default::default() });
    assert_eq!(plan, [(1, "2".to_string())], "released pages keep their name");
}

#[test]
fn sub_pages_stay_below_a_released_page() {
    // Issue #2802: page 2 is released and keeps its name, so 2.a must not become 51.a.
    let named = |names: &[&str], locked: usize, start: u32| {
        let mut prj = Project { pages: Vec::new().into(), ..Default::default() };
        for name in names {
            let id = prj.new_id();
            prj.pages.push(Page::new(id, name, "", PageKind::Schematic));
        }
        prj.pages[locked].locked = true;
        renumber_pages(&mut prj, &PageNumbering { start, ..Default::default() });
        prj.pages.iter().map(|p| p.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(named(&["1", "2", "2.a", "2.b", "3", "3.a"], 1, 50), ["50", "2", "2.a", "2.b", "52", "52.a"]);
    // A released sub-page keeps its name; the others follow their page.
    assert_eq!(named(&["1", "1.a", "1.b"], 1, 50), ["50", "1.a", "50.b"]);
    // The run starts at a released sub-page.
    assert_eq!(named(&["7.a", "7.b", "8"], 0, 50), ["7.a", "7.b", "51"]);
}

#[test]
fn pages_are_numbered_per_section_after_the_section_number() {
    let mut prj = Project::default();
    let a = sections::add(&mut prj, 0, "");
    let b = sections::add(&mut prj, a, "");
    sections::set_number(&mut prj, a, "5").unwrap();
    for (name, section) in [("5.4", a), ("5.4.a", a), ("x", a), ("5.1.7", b), ("3", 0)] {
        let id = prj.new_id();
        let mut pg = Page::new(id, name, "", PageKind::Schematic);
        pg.section = section;
        prj.pages.push(pg);
    }
    sections::sort_pages(&mut prj);
    renumber_pages(&mut prj, &PageNumbering::default());
    let names: Vec<&str> = prj.pages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["1", "2", "5.1", "5.1.a", "5.2", "5.1.1"]);

    let opts = PageNumbering { sections: true, ..Default::default() };
    assert_eq!(plan_pages(&prj, &opts).len(), 4);
    assert_eq!(renumber_pages(&mut prj, &opts), 4);
    let names: Vec<&str> = prj.pages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["1", "2", "1.1", "1.1.a", "1.2", "1.1.1"]);
}

#[test]
fn renumbering_leaves_the_tags_of_unplaced_devices_alone() {
    let mut prj = project();
    // -K2 is only in the device list, -K4 only in a cabinet layout.
    prj.devices.insert("-K2".into(), crate::model::DeviceData { description: "Fan".into(), ..Default::default() });
    prj.layout.enclosures.push(Default::default());
    prj.layout.enclosures[0].items.push(crate::panel::PanelItem { id: 99, tag: "-K4".into(), ..Default::default() });
    let plan = plan_devices(&prj, &DeviceNumbering::default());
    assert!(plan.iter().all(|(_, new)| new != "-K2" && new != "-K4"), "{plan:?}");
    renumber_devices(&mut prj, &DeviceNumbering::default());
    assert_eq!(prj.devices["-K2"].description, "Fan");
    // The pump moved with its coil and was not merged into another device.
    assert_eq!(prj.devices.values().filter(|d| d.description == "Pump").count(), 1);
}

#[test]
fn numbering_from_the_largest_start_value_does_not_overflow() {
    let mut prj = project();
    let opts = DeviceNumbering { start: u32::MAX, ..Default::default() };
    let plan = plan_devices(&prj, &opts);
    assert!(plan.iter().any(|(_, new)| new == "-K4294967296"), "{plan:?}");
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "9", "", PageKind::Schematic));
    let pages = plan_pages(&prj, &PageNumbering { start: u32::MAX, step: u32::MAX, ..Default::default() });
    assert_eq!(pages.last().map(|p| p.1.as_str()), Some("12884901885"));
}

#[test]
fn a_format_with_a_width_pads_the_page_and_marks_every_tag_as_given_automatically() {
    let mut prj = project();
    let opts = DeviceNumbering { format: "{letter}{page:2}.{n:2}".into(), ..DeviceNumbering::default() };
    let renamed = renumber_devices(&mut prj, &opts);
    assert_eq!(tags(&prj), ["-K01.01", "-K01.02", "-K02.01", "-X4", "=A2-K01.01"]);
    let given: Vec<&str> = prj.numbering.given.iter().map(|g| g.value.as_str()).collect();
    assert_eq!(given, renamed.iter().map(|(_, new)| new.as_str()).collect::<Vec<_>>());
    // A format that cannot be read renames nothing.
    assert!(plan_devices(&prj, &DeviceNumbering { format: "{letter}{page:x}".into(), ..DeviceNumbering::default() }).is_empty());
}

#[test]
fn renumbering_marks_the_pages_it_renames_and_makes_no_step_without_a_change() {
    use crate::allocation::PAGE;
    use crate::history::History;
    let mut prj = project();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "9", "", PageKind::Schematic));
    let mut history = History::new(&prj);
    assert_eq!(renumber_pages(&mut prj, &PageNumbering::default()), 1);
    let marks: Vec<_> = prj.numbering.given.iter().map(|g| (g.group.as_str(), g.scope.clone(), g.value.as_str())).collect();
    assert_eq!(marks, [(PAGE, id.to_string(), "3")]);
    assert!(prj.numbering.is_empty() && history.track_ops(&prj, Vec::new(), "renumber_pages"));
    prj.numbering.given.clear();
    // Again: nothing changes, nothing is marked, no undo step.
    history = History::new(&prj);
    assert_eq!(renumber_pages(&mut prj, &PageNumbering::default()), 0);
    assert!(prj.numbering.given.is_empty() && !history.track_ops(&prj, Vec::new(), "renumber_pages"));
    assert!(history.next_undo().is_none());
    // A page whose section gets another number has a new name, too: it is marked with the one it ends with.
    let s = crate::sections::add(&mut prj, 0, "Main");
    prj.sections[0].number = "5".into();
    prj.pages[2].section = s;
    prj.pages[2].name = "5.1".into();
    assert_eq!(renumber_pages(&mut prj, &PageNumbering { sections: true, ..Default::default() }), 1);
    assert_eq!(prj.numbering.given.iter().map(|g| (g.scope.clone(), g.value.as_str())).collect::<Vec<_>>(), [(id.to_string(), "1.1")]);
}

#[test]
fn devices_are_numbered_by_the_types_of_their_pages() {
    use crate::model::page_types::PageType;
    let mut prj = Project::default();
    prj.page_types.push(PageType { key: "draft".into(), base: "schematic".into(), ..Default::default() });
    prj.page_types.push(PageType { key: "wired".into(), base: "overview".into(), analysed: true, ..Default::default() });
    for (name, kind, ty, tag) in [("2", PageKind::Schematic, "draft", "-K1"), ("3", PageKind::Overview, "wired", "-K8"), ("4", PageKind::Overview, "", "-K2")] {
        let id = prj.new_id();
        let mut page = Page::new(id, name, "", kind);
        page.type_key = ty.into();
        let id = prj.new_id();
        page.symbols.push(SymbolInst { id, sym: "coil".into(), pos: p(60.0, 100.0), tag: tag.into(), ..Default::default() });
        prj.pages.push(page);
    }
    // The drafts keep their tags, and no other device takes them.
    assert_eq!(renumber_devices(&mut prj, &DeviceNumbering::default()), [("-K8".to_string(), "-K3".to_string())]);
    assert_eq!(tags(&prj), ["-K1", "-K2", "-K3"]);
}

#[test]
fn a_device_beside_a_placed_ladder_is_numbered_by_its_rung() {
    let mut prj = project();
    prj.pages[0].name = "20".into();
    let q = prj.pages[0].symbols[0].pos;
    let rungs = crate::frame::Rungs { first: 5, count: 1, ..Default::default() };
    prj.pages[0].texts.push(crate::model::TextItem { id: 900, pos: q - p(4.0, 0.0), rungs: Some(rungs), ..Default::default() });
    let opts = DeviceNumbering { format: "page & column & letter".into(), ..Default::default() };
    let plan = plan_devices(&prj, &opts);
    let new = |tag: &str| plan.iter().find(|(old, _)| old == tag).map(|(_, new)| new.as_str());
    assert_eq!(new("-K7"), Some("-2005K"));
    assert_eq!(new("-K3"), Some("-202K"), "left of the ladder: page and column");
}

/// One page with a coil for every tag, side by side.
fn row(tags: &[&str]) -> Project {
    let mut prj = Project::default();
    let frame = crate::frame::of_page(&prj, 0);
    for (i, tag) in tags.iter().enumerate() {
        let id = prj.new_id();
        let x = frame.area().min.x + frame.column_width() * (i as f32 + 0.5);
        prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), pos: p(x, 100.0), tag: (*tag).into(), ..Default::default() });
    }
    prj
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// The example of F25.9: K1, K1, KT1, KA1. Two devices of one structure cannot have the same tag here (their symbols would
/// be functions of one device), so that the second K1 is one to be numbered later: `-K1?`.
#[test]
fn a_group_counts_the_letters_together() {
    let group = DeviceNumbering { group: true, ..Default::default() };
    let mut prj = row(&["-K1", "-K1?", "-KT1", "-KA1"]);
    assert_eq!(plan_devices(&prj, &DeviceNumbering::default()), pairs(&[("-K1?", "-K2")]));
    assert_eq!(renumber_devices(&mut prj, &group), pairs(&[("-K1?", "-K2"), ("-KT1", "-KT3"), ("-KA1", "-KA4")]));
    assert_eq!(tags(&prj), ["-K1", "-K2", "-KA4", "-KT3"]);
    assert!(renumber_devices(&mut prj, &group).is_empty());
    // Every structure counts on its own, and with letters in the middle the format groups all the same.
    assert_eq!(plan_devices(&row(&["-K7", "=A2-KT7", "-KA7"]), &group), pairs(&[("-K7", "-K1"), ("=A2-KT7", "=A2-KT1"), ("-KA7", "-KA2")]));
    let middle = DeviceNumbering { format: "page & letter & pad(n, 2)".into(), ..group.clone() };
    assert_eq!(plan_devices(&row(&["-K7", "-KT7"]), &middle), pairs(&[("-K7", "-1K01"), ("-KT7", "-1KT02")]));
    // The numbers of devices that keep their tags are taken for the group, those of terminal strips are not.
    let mut prj = row(&["-KT1", "-K8", "-X2"]);
    prj.pages[0].symbols[2].sym = "term".into();
    let one = DeviceNumbering { devices: BTreeSet::from(["-K8".to_string()]), ..Default::default() };
    assert_eq!(plan_devices(&prj, &one), pairs(&[("-K8", "-K1")]));
    assert_eq!(plan_devices(&prj, &DeviceNumbering { group: true, ..one }), pairs(&[("-K8", "-K2")]));
}

#[test]
fn only_the_devices_to_be_numbered_later_get_numbers() {
    let prj = row(&["-K5", "-K1?", "-Q9", "-K2", "=A2-Q1?"]);
    let open = DeviceNumbering { only_open: true, ..Default::default() };
    assert_eq!(plan_devices(&prj, &open), pairs(&[("-K1?", "-K1"), ("=A2-Q1?", "=A2-Q1")]));
    // Without it such a device is numbered with the others.
    assert_eq!(plan_devices(&prj, &DeviceNumbering::default()), pairs(&[("-K5", "-K1"), ("-K1?", "-K2"), ("-Q9", "-Q1"), ("-K2", "-K3"), ("=A2-Q1?", "=A2-Q1")]));
    assert!(!structure::is_open_tag("?17-K1") && !structure::is_open_tag("-K1"));
}

#[test]
fn a_run_numbers_only_the_devices_or_the_structure_given() {
    let prj = row(&["-K9", "=A2-K9", "=A2.P1-K9", "=A2.P1+C1-K8", "=A20-K9", "-K7", "-K1"]);
    let only = DeviceNumbering { devices: BTreeSet::from(["-K7".to_string(), "=A20-K9".to_string()]), ..Default::default() };
    assert_eq!(plan_devices(&prj, &only), pairs(&[("=A20-K9", "=A20-K1"), ("-K7", "-K2")]), "-K1 keeps its tag");
    let within = |structure: &str| plan_devices(&prj, &DeviceNumbering { structure: structure.into(), ..Default::default() });
    assert_eq!(within("=A2"), pairs(&[("=A2-K9", "=A2-K1"), ("=A2.P1-K9", "=A2.P1-K1"), ("=A2.P1+C1-K8", "=A2.P1+C1-K1")]));
    assert_eq!(within("+C1"), pairs(&[("=A2.P1+C1-K8", "=A2.P1+C1-K1")]));
    assert!(within("A2").is_empty(), "no structure");
    assert_eq!(within("").len(), 7);
}

#[test]
fn tags_given_by_hand_replace_those_of_the_numbering_and_a_clash_renames_none() {
    let mut prj = row(&["-K4", "-K5", "-K6", "-Q1"]);
    prj.cables.push(crate::model::Cable { id: 900, tag: "-W1".into(), ..Default::default() });
    let with = |tags: &[(&str, &str)]| DeviceNumbering { letters: vec!["K".into()], tags: pairs(tags).into_iter().collect(), ..Default::default() };
    let problems = |prj: &Project, opts: &DeviceNumbering| device_plan(prj, opts).into_iter().filter_map(|d| Some((d.old, d.problem?))).collect::<Vec<_>>();
    // Outside the run, a cable, twice in the run, no tags.
    for (tag, wrong) in [("-Q1", 1), ("-W1", 1), ("-K3", 2), ("", 1), ("K7", 1), ("-K7?", 1), ("-K 7", 1)] {
        let opts = with(&[("-K4", tag)]);
        assert_eq!(problems(&prj, &opts).len(), wrong, "{tag}");
        let before = prj.clone();
        assert!(renumber_devices(&mut prj, &opts).is_empty() && prj == before, "{tag}");
    }
    // The other devices are counted as without it; one that is not in the run is left alone.
    let opts = with(&[("-K4", " -K9 "), ("-Q1", "-Q5")]);
    assert_eq!((plan_devices(&prj, &opts), problems(&prj, &opts)), (pairs(&[("-K4", "-K9"), ("-K5", "-K2"), ("-K6", "-K3")]), Vec::new()));
    // The tag a device of the run gives up is free, and a tag typed is not marked as given automatically.
    let opts = with(&[("-K4", "-K6")]);
    assert_eq!(renumber_devices(&mut prj, &opts), pairs(&[("-K4", "-K6"), ("-K5", "-K2"), ("-K6", "-K3")]));
    assert_eq!(prj.pages[0].symbols.iter().map(|s| s.tag.as_str()).collect::<Vec<_>>(), ["-K6", "-K2", "-K3", "-Q1"]);
    assert_eq!(prj.numbering.given.iter().map(|g| g.value.as_str()).collect::<Vec<_>>(), ["-K2", "-K3"]);
}

#[test]
fn devices_placed_without_a_tag_get_theirs_from_the_run() {
    use crate::allocation::Insertion;
    let mut prj = project();
    prj.device_tags.insertion = Insertion::Empty;
    let (coil, no) = (prj.symbol("coil").unwrap(), prj.symbol("no").unwrap());
    let col = |prj: &Project, c: usize| { let f = crate::frame::of_page(prj, 0); f.area().min.x + f.column_width() * c as f32 + 8.0 };
    let mut ctx = ops::PlaceCtx::default();
    ctx.last_main.insert(coil.letter.into(), "-K3".into());
    let at = col(&prj, 2);
    for (def, y) in [(&coil, 120.0), (&no, 160.0)] {
        let s = ops::new_symbol(&mut prj, 0, &ctx, def, p(at, y), 0, false);
        assert!(s.tag.is_empty(), "nor the tag of the device placed last");
        prj.pages[0].symbols.push(s);
    }
    let bare = untagged(&prj);
    assert_eq!(bare.len(), 1, "a contact without a tag is no device");
    let given = prj.numbering.clone();
    // A run without the option leaves it.
    assert!(plan_devices(&prj, &DeviceNumbering::default()).iter().all(|(old, _)| !old.is_empty()));
    // Only the new one, with the first number no device has.
    let how = DeviceNumbering { only_open: true, untagged: true, ..Default::default() };
    assert_eq!(plan_devices(&prj, &how), [(String::new(), "-K2".to_string())]);
    assert!(plan_devices(&prj, &DeviceNumbering { letters: vec!["Q".into()], ..how.clone() }).is_empty());
    assert!(plan_devices(&prj, &DeviceNumbering { pages: vec![1], ..how.clone() }).is_empty());
    // With the others it takes its place in schematic order: after -K3 and before -K7.
    let all = plan_devices(&prj, &DeviceNumbering { untagged: true, ..Default::default() });
    assert!(all.contains(&(String::new(), "-K2".into())) && all.contains(&("-K3".into(), "-K1".into())) && all.contains(&("-K7".into(), "-K3".into())), "{all:?}");
    assert_eq!(prj.numbering, given);
    renumber_devices(&mut prj, &how);
    assert_eq!(prj.pages[0].symbols.iter().find(|s| s.id == bare[0].1).unwrap().tag, "-K2");
    assert!(untagged(&prj).is_empty());
    // Shown on a released page too it stays without one, and so it does on one.
    prj.pages[0].symbols.iter_mut().find(|s| s.id == bare[0].1).unwrap().set_tag("");
    let mut shown = prj.clone();
    let id = shown.new_id();
    let mut page = crate::model::Page::new(shown.new_id(), "99", "", crate::model::PageKind::Schematic);
    page.symbols.push(crate::model::SymbolInst { id, sym: coil.key.to_string(), function: bare[0].1, ..Default::default() });
    shown.pages.push(page);
    assert_eq!(plan_devices(&shown, &how).len(), 1);
    shown.pages.last_mut().unwrap().locked = true;
    assert!(plan_devices(&shown, &how).is_empty());
    prj.pages[0].locked = true;
    assert!(plan_devices(&prj, &how).is_empty());
}
