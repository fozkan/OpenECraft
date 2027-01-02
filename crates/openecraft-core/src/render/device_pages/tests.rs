use super::*;
use crate::sample::demo_project;

#[derive(Default)]
struct Rec {
    texts: Vec<(P, String)>,
    links: Vec<(P, usize, P)>,
}

impl Draw for Rec {
    fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
    fn poly(&mut self, _: &[P], _: bool, _: f32, _: Ink, _: bool) {}
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
    fn text(&mut self, pos: P, text: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {
        self.texts.push((pos, text.to_string()));
    }
    fn link_at(&mut self, min: P, _: P, page: usize, at: P) {
        self.links.push((min, page, at));
    }
}

fn drawn(prj: &Project, page: &DevicePage) -> Rec {
    let mut d = Rec::default();
    draw(&mut d, prj, page);
    d
}

fn all(prj: &Project) -> Vec<usize> {
    (0..prj.pages.len()).collect()
}

#[test]
fn a_page_lists_the_data_the_parts_and_every_placement_of_a_device() {
    let mut prj = demo_project();
    prj.devices.get_mut("-K1").unwrap().description = "Main contactor".into();
    let an = Analysis::build(&prj);
    let pages = pages(&prj, &an, &all(&prj), &Choice::default());
    let tags: Vec<&str> = pages.iter().filter(|p| p.nth == 0).map(|p| p.tag.as_str()).collect();
    assert_eq!(tags, an.index.sorted_tags().into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>());
    let k1 = drawn(&prj, pages.iter().find(|p| p.tag == "-K1").unwrap());
    let has = |text: &str| k1.texts.iter().any(|(_, t)| t.contains(text));
    let part = &prj.devices.get("-K1").unwrap().parts[0].number;
    assert!(has("-K1") && has("Main contactor") && has(part) && has("Placements"));
    assert!(!has("Total price") && !has("Supplier") && !has("Number of parts"));
    // What the device has from its part stands with the part alone.
    assert_eq!(k1.texts.iter().filter(|(_, t)| t == "Width").count(), prj.devices.get("-K1").unwrap().parts.len());
    // The terminals of a strip are told apart.
    let x1 = drawn(&prj, pages.iter().find(|p| p.tag == "-X1").unwrap());
    for terminal in ["1", "2", "3", "PE"] {
        assert!(x1.texts.iter().any(|(_, t)| t.split("   ").nth(1) == Some(terminal)), "{terminal}: {:?}", x1.texts);
    }
    let e = &an.index.devices["-K1"];
    let locs: Vec<(usize, P)> = places(e).iter().flat_map(|(_, l)| l.iter()).map(|l| (l.page, l.pos)).collect();
    assert!(locs.len() > 1);
    let links: Vec<(usize, P)> = k1.links.iter().map(|(_, page, at)| (*page, *at)).collect();
    assert_eq!(links[0], (e.mains[0].page, e.mains[0].pos), "the title leads to the main function");
    assert_eq!(links[1..], locs, "a link to every placement");
}

#[test]
fn only_devices_of_the_chosen_pages_have_one_and_link_only_to_them() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let home = an.index.devices["-K1"].mains[0].page;
    let some = pages(&prj, &an, &[home], &Choice::default());
    assert!(some.iter().any(|p| p.tag == "-K1") && some.len() < pages(&prj, &an, &all(&prj), &Choice::default()).len());
    assert!(some.iter().flat_map(|p| drawn(&prj, p).links).all(|(_, page, _)| page == home));
    let links = links(&prj, &an, &[home], &some, false);
    let links = &links[&home];
    let k1 = some.iter().position(|p| p.tag == "-K1").unwrap();
    let main = an.index.devices["-K1"].mains[0].pos;
    assert!(links.iter().any(|(r, to)| *to == Target::Device(k1) && r.min.x <= main.x && main.x <= r.max.x && r.min.y <= main.y && main.y <= r.max.y));
    assert!(pages(&prj, &an, &[], &Choice::default()).is_empty());
    // The filter takes whole tags, whatever their case.
    let tags = |filter: &str| devices(&an, &all(&prj), filter).cloned().collect::<Vec<_>>();
    assert_eq!(tags("-k1"), ["-K1"]);
    assert_eq!(tags("-S*, -m1"), ["-M1", "-S1", "-S2", "-S3", "-S4"]);
    assert!(tags("K1").is_empty() && tags("").len() == an.index.devices.len());
}

#[test]
fn a_long_list_goes_on_on_a_further_page() {
    let mut prj = demo_project();
    prj.devices.get_mut("-K1").unwrap().description = vec!["A line of the description"; 150].join("\n");
    let an = Analysis::build(&prj);
    let of: Vec<DevicePage> = pages(&prj, &an, &all(&prj), &Choice::default()).into_iter().filter(|p| p.tag == "-K1").collect();
    assert!(of.len() >= 3 && of.iter().enumerate().all(|(i, p)| p.nth == i));
    assert_eq!((of[0].title(), of[1].title()), ("-K1".to_string(), "-K1 (2)".to_string()));
    let texts: Vec<(P, String)> = of.iter().flat_map(|p| drawn(&prj, p).texts).collect();
    assert_eq!(texts.iter().filter(|(_, t)| t == "A line of the description").count(), 150);
    assert!(texts.iter().all(|(at, _)| at.y < SHEET.1 - MARGIN), "nothing below the margin");
    // A heading is not the last line of a page.
    assert!(of.iter().all(|p| !matches!(p.lines.last(), Some(Line::Heading(_)))));
}

/// The areas of the symbol at `l`, from left to right.
fn at(prj: &Project, links: &HashMap<usize, Vec<(R, Target)>>, l: &Loc) -> Vec<Target> {
    let symbols = prj.symbol_table();
    let s = prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id).unwrap();
    let b = s.bounds(&symbols.get(&s.sym).unwrap());
    let inside = |r: &R| r.min.x >= b.min.x - 0.01 && r.max.x <= b.max.x + 0.01 && r.min.y == b.min.y && r.max.y == b.max.y;
    let mut of: Vec<(R, Target)> = links.get(&l.page).into_iter().flatten().filter(|(r, _)| inside(r)).copied().collect();
    of.sort_by(|a, b| a.0.min.x.total_cmp(&b.0.min.x));
    of.into_iter().map(|(_, to)| to).collect()
}

#[test]
fn a_chain_leads_through_every_symbol_of_a_device_and_back() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let sel = all(&prj);
    let e = &an.index.devices["-K1"];
    let locs: Vec<&Loc> = places(e).iter().flat_map(|(_, l)| l.iter()).collect();
    let n = locs.len();
    assert!(n > 2 && e.mains.len() == 1);
    let place = |i: usize| Target::Place(locs[i % n].page, locs[i % n].pos);
    let chain = links(&prj, &an, &sel, &[], true);
    // The main function has no page to lead to in the middle.
    assert_eq!(at(&prj, &chain, locs[0]), [place(1), place(n - 1)]);
    for (i, l) in locs.iter().enumerate().skip(1) {
        assert_eq!(at(&prj, &chain, l), [place(i + 1), place(0), place(i + n - 1)], "{i}");
    }
    // With the pages of the devices the main function leads to its own, the others still to the main function.
    let pages = pages(&prj, &an, &sel, &Choice::default());
    let k1 = Target::Device(pages.iter().position(|p| p.tag == "-K1").unwrap());
    let both = links(&prj, &an, &sel, &pages, true);
    assert_eq!(at(&prj, &both, locs[0]), [place(1), k1, place(n - 1)]);
    assert_eq!(at(&prj, &both, locs[1])[1], place(0));
    // Only with the chain.
    assert!(links(&prj, &an, &sel, &[], false).is_empty());
    assert_eq!(at(&prj, &links(&prj, &an, &sel, &pages, false), locs[0]), [k1]);
}

#[test]
fn a_chain_leaves_out_the_pages_not_exported() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let e = &an.index.devices["-K1"];
    let away = e.auxs.iter().find(|l| l.page != e.mains[0].page).unwrap().page;
    let chain = links(&prj, &an, &[away], &[], true);
    assert!(chain.keys().all(|page| *page == away));
    assert!(chain.values().flatten().all(|(_, to)| matches!(to, Target::Place(page, _) if *page == away)));
}

/// The names and values of the rows of the first page of a device, and its headings.
fn content(prj: &Project, tag: &str, choice: &Choice) -> (Vec<(String, String)>, Vec<String>) {
    let an = Analysis::build(prj);
    let page = pages(prj, &an, &all(prj), choice).into_iter().find(|p| p.tag == tag).unwrap();
    let (mut rows, mut headings) = (Vec::new(), Vec::new());
    for line in page.lines {
        match line {
            Line::Heading(text) => headings.push(text),
            Line::Row { name, value, .. } => rows.push((name, value)),
        }
    }
    (rows, headings)
}

#[test]
fn a_page_shows_the_chosen_properties_in_their_order_under_their_names() {
    let mut prj = demo_project();
    let note = PropDef { key: "user.note".into(), name: "Remark".into(), class: ObjectClass::Device, ..Default::default() };
    properties::define(&mut prj, note).unwrap();
    let device = Object::Device("-K1".into());
    properties::set(&mut prj, &device, "user.note", "Check yearly").unwrap();
    prj.devices.get_mut("-K1").unwrap().description = "Main contactor".into();
    // A property the project defines stands on the page without a choice too.
    assert!(content(&prj, "-K1", &Choice::default()).0.contains(&("Remark".into(), "Check yearly".into())));

    let choice = Choice::new(&prj, "", "parts, properties", "remark; device.width = Room; device.description=Purpose; device.location_note", "part.manufacturer=Maker; part.number").unwrap_err();
    assert!(choice.contains("device.location_note"), "{choice}");
    let choice = Choice::new(&prj, "", "parts, properties", "remark; device.width = Room; device.description=Purpose", "part.manufacturer=Maker; part.number").unwrap();
    let (rows, headings) = content(&prj, "-K1", &choice);
    let parts = prj.devices.get("-K1").unwrap().parts.len();
    assert_eq!(headings.last().map(String::as_str), Some("Properties"));
    assert_eq!(headings.len(), parts + 1, "no placements: {headings:?}");
    assert_eq!(rows[0].0, "Maker");
    assert_eq!(rows[1].1, prj.devices.get("-K1").unwrap().parts[0].number);
    // The width comes from the part: chosen, it is shown.
    let names: Vec<&str> = rows[2 * parts..].iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Remark", "Room", "Purpose"]);
    // Without a value there is no row, and no heading over nothing.
    prj.devices.get_mut("-K1").unwrap().description.clear();
    let (rows, headings) = content(&prj, "-K1", &Choice::new(&prj, "", "properties", "device.description", "").unwrap());
    assert!(rows.is_empty() && headings.is_empty());
}

#[test]
fn a_property_with_several_values_has_a_row_for_each() {
    let mut prj = demo_project();
    properties::define(&mut prj, PropDef { key: "user.step".into(), name: "Step".into(), class: ObjectClass::Device, indices: 3, ..Default::default() }).unwrap();
    for (key, value) in [("user.step[1]", "Open"), ("user.step[3]", "Close")] {
        properties::set(&mut prj, &Object::Device("-K1".into()), key, value).unwrap();
    }
    let rows = |list: &str| content(&prj, "-K1", &Choice::new(&prj, "", "properties", list, "").unwrap()).0;
    let pair = |name: &str, value: &str| (name.to_string(), value.to_string());
    assert_eq!(rows("user.step"), [pair("Step [1]", "Open"), pair("Step [3]", "Close")]);
    assert_eq!(rows("Step=Work"), [pair("Work [1]", "Open"), pair("Work [3]", "Close")]);
    assert_eq!(rows("user.step[3]=Last"), [pair("Last", "Close")]);
}

#[test]
fn a_choice_names_what_it_does_not_know() {
    let prj = demo_project();
    let error = |areas: &str, device: &str, part: &str| Choice::new(&prj, "", areas, device, part).unwrap_err();
    assert!(error("prices", "", "").contains("prices"));
    assert!(error("", "device.nothing", "").contains("device.nothing"));
    // Each list takes the properties of its own kind only.
    assert!(error("", "part.number", "").contains("part.number"));
    assert!(error("", "", "device.description").contains("device.description"));
    assert!(error("", "device.description; device.description=Twice", "").contains("device.description"));
    assert_eq!(Choice::new(&prj, " ", " , ", ";", "").unwrap(), Choice::default());
}
