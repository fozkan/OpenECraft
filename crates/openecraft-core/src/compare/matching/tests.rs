use super::*;
use crate::model::comparison::MatchKey;
use crate::model::{Page, PageKind};
use crate::sample::demo_project;

/// The pages of the demo (without that of the panel layout, which stays in its project) copied into a new project of
/// the client `client`: two of them have no id in common.
fn copy(client: u16) -> Project {
    let demo = demo_project();
    let mut prj = Project { client, ..Project::default() };
    prj.pages.clear();
    let pages: Vec<usize> = (0..demo.pages.len()).filter(|i| crate::transfer::copies(demo.pages[*i].kind)).collect();
    crate::transfer::copy_pages_at(&demo, &pages, &mut prj, 0, None).unwrap();
    prj
}

fn of<'a>(m: &'a Matched, object: &str) -> Vec<&'a ObjectChange> {
    m.changes.iter().filter(|c| c.object == object).collect()
}

/// The standard scheme without the project settings.
fn scheme() -> ComparisonScheme {
    ComparisonScheme { settings: false, ..ComparisonScheme::standard() }
}

#[test]
fn a_project_equals_itself_by_every_key() {
    let prj = demo_project();
    let m = matched(&prj, &prj.clone(), &ComparisonScheme::standard()).unwrap();
    assert_eq!(m.changes, []);
    assert_eq!(m.paired[0], ("Page", prj.pages.len()));
    assert_eq!(m.paired[1], ("Device", prj.device_tags().len()));
}

#[test]
fn projects_without_common_ids_pair_by_their_keys() {
    let (a, mut b) = (copy(3), copy(7));
    assert!(a.pages.iter().all(|p| b.pages.iter().all(|q| p.id != q.id)), "no common ids");
    // By id nothing pairs.
    assert!(changes::changes(&a, &b).iter().any(|c| c.object == "Page" && c.kind == Kind::Removed));
    let m = matched(&a, &b, &scheme()).unwrap();
    assert_eq!((of(&m, "Page"), m.paired[0]), (vec![], ("Page", a.pages.len())));
    assert!(!of(&m, "Device").iter().any(|c| c.kind != Kind::Changed), "{:?}", of(&m, "Device"));

    // A changed text, a page more and a page less.
    let at = b.pages.iter().position(|p| p.symbols.iter().any(|s| !s.is_placement() && !s.tag.is_empty())).unwrap();
    let before = m.changes.len();
    b.pages[at].description = "Rebuilt".into();
    let id = b.new_id();
    b.pages.push(Page::new(id, "99", "extra", PageKind::Schematic));
    let m = matched(&a, &b, &scheme()).unwrap();
    let pages = of(&m, "Page");
    assert_eq!(m.changes.len(), before + 2, "{pages:?}");
    assert!(pages.iter().any(|c| c.kind == Kind::Changed && c.new == "Rebuilt" && c.id == Some(b.pages[at].id) && c.old_id == Some(a.pages[at].id)));
    assert!(pages.iter().any(|c| c.kind == Kind::Added && c.id == Some(id)));
    // The other way round the page is removed.
    let back = matched(&b, &a, &scheme()).unwrap();
    assert!(of(&back, "Page").iter().any(|c| c.kind == Kind::Removed && c.id == Some(id)));
}

/// Two projects of pages with these names and descriptions, the ids of the second ones moved on.
fn pages(a: &[(&str, &str)], b: &[(&str, &str)]) -> (Project, Project) {
    let make = |skip: usize, list: &[(&str, &str)]| {
        let mut prj = Project::default();
        prj.pages.clear();
        (0..skip).for_each(|_| _ = prj.new_id());
        for (name, description) in list {
            let id = prj.new_id();
            prj.pages.push(Page::new(id, name, description, PageKind::Schematic));
        }
        prj
    };
    (make(0, a), make(50, b))
}

fn by(keys: &[&str]) -> ComparisonScheme {
    let keys = keys.iter().map(|k| MatchKey { format: k.to_string(), within: false }).collect();
    let rule = KindRule { kind: Compared::Page, keys, properties: vec!["page.name".into()], added_removed: true };
    ComparisonScheme { name: "test".into(), kinds: vec![rule], settings: false }
}

#[test]
fn a_key_that_is_not_unique_pairs_nothing_and_is_reported_until_a_later_key_tells() {
    let (a, b) = pages(&[("1", "Motor"), ("2", "Motor"), ("3", "Pump")], &[("1", "Motor"), ("2", "Motor"), ("4", "Pump")]);
    let m = matched(&a, &b, &by(&["page.description"])).unwrap();
    assert_eq!(m.paired, [("Page", 1)]);
    assert_eq!(m.ambiguous.len(), 1);
    assert_eq!((m.ambiguous[0].key.as_str(), m.ambiguous[0].a.len(), m.ambiguous[0].b.len()), ("Motor", 2, 2));
    // The pair of the unique key is compared; the ambiguous ones are neither added nor removed.
    assert_eq!(m.changes.iter().map(|c| (c.kind, c.old.as_str(), c.new.as_str())).collect::<Vec<_>>(), [(Kind::Changed, "3", "4")]);
    let m = matched(&a, &b, &by(&["page.description", "page.name"])).unwrap();
    assert_eq!((m.paired[0], m.ambiguous.len(), m.changes.len()), (("Page", 3), 0, 1));
    // Two against one that a later key pairs: the one left is alone, so it is removed.
    let (a, b) = pages(&[("1", "Motor"), ("2", "Motor")], &[("1", "Motor")]);
    let m = matched(&a, &b, &by(&["page.description", "page.name"])).unwrap();
    assert_eq!((m.ambiguous.len(), m.changes.iter().map(|c| c.kind).collect::<Vec<_>>()), (0, vec![Kind::Removed]));
}

/// The one page of the other side is a candidate of all four, by two keys.
#[test]
fn an_object_whose_candidate_a_later_key_lists_is_ambiguous_too() {
    let (a, b) = pages(&[("1", "Motor"), ("2", "Motor"), ("3", ""), ("3", "")], &[("3", "Motor")]);
    let m = matched(&a, &b, &by(&["page.description", "page.name"])).unwrap();
    assert_eq!(m.changes, []);
    assert_eq!(m.ambiguous.iter().map(|g| (g.key.as_str(), g.a.len(), g.b.len())).collect::<Vec<_>>(), [("Motor", 2, 0), ("3", 2, 1)]);
}

#[test]
fn foreign_keys_pair_first_and_whether_objects_of_one_side_count_is_the_schemes() {
    let (mut a, mut b) = pages(&[("1", "x"), ("2", "y")], &[("1", "x"), ("2", "y")]);
    // The system says page 1 of a is page 2 of b.
    a.foreign_keys.put("erp", "P-1", Some(a.pages[0].id));
    b.foreign_keys.put("erp", "P-1", Some(b.pages[1].id));
    let m = matched(&a, &b, &by(&["page.name"])).unwrap();
    let kinds = |m: &Matched| m.changes.iter().map(|c| (c.kind, c.old.clone(), c.new.clone())).collect::<Vec<_>>();
    assert_eq!(kinds(&m), [(Kind::Changed, "1".into(), "2".into()), (Kind::Added, String::new(), String::new()), (Kind::Removed, String::new(), String::new())]);
    let mut quiet = by(&["page.name"]);
    quiet.kinds[0].added_removed = false;
    assert_eq!(kinds(&matched(&a, &b, &quiet).unwrap()), [(Kind::Changed, "1".into(), "2".into())]);
}

#[test]
fn a_function_pairs_within_its_device_only_and_moves_with_it() {
    let (a, mut b) = (copy(3), copy(7));
    let m = matched(&a, &b, &scheme()).unwrap();
    assert_eq!(m.changes.iter().filter(|c| c.kind == Kind::Moved).count(), 0);
    // A symbol goes to another page.
    let from = b.pages.iter().position(|p| p.symbols.iter().any(|s| !s.is_placement() && !s.tag.is_empty() && !s.label.is_empty())).unwrap();
    let at = b.pages[from].symbols.iter().position(|s| !s.is_placement() && !s.tag.is_empty() && !s.label.is_empty()).unwrap();
    let symbol = b.pages[from].symbols.remove(at);
    let (id, to) = (symbol.id, (from + 1) % b.pages.len());
    b.pages[to].symbols.push(symbol);
    let m = matched(&a, &b, &scheme()).unwrap();
    let moved: Vec<_> = m.changes.iter().filter(|c| c.kind == Kind::Moved).collect();
    assert_eq!(moved.iter().map(|c| (c.id, c.page)).collect::<Vec<_>>(), [(Some(id), Some(b.pages[to].id))]);
}

#[test]
fn a_scheme_that_cannot_hold_is_refused() {
    let (a, b) = pages(&[("1", "x")], &[("1", "x")]);
    let refused = |s: ComparisonScheme| matched(&a, &b, &s).unwrap_err();
    assert!(!refused(by(&["page.name &"])).is_empty());
    refused(by(&[]));
    refused(by(&[" "]));
    let mut within = by(&["page.name"]);
    within.kinds[0].keys[0].within = true;
    refused(within);
    let mut twice = by(&["page.name"]);
    twice.kinds.push(twice.kinds[0].clone());
    refused(twice);
    let mut unknown = by(&["page.name"]);
    unknown.kinds[0].properties.push("page.nothing_like_it".into());
    assert!(refused(unknown).contains("page.nothing_like_it"));
}
