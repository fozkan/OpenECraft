use super::*;

const BY_PARENT: &str = "system;code;name;parent\nTEST-1.0;12-00;Gadgets;\n;12-01;Blinkers;12-00\n;12-01-07;Round blinkers;1201\n;99;Loose ends;77\n";

fn codes(tree: &ClassTree, places: &[usize]) -> Vec<String> {
    places.iter().map(|i| tree.at(*i).unwrap().code.clone()).collect()
}

#[test]
fn a_list_with_parents_or_levels_is_a_tree() {
    let tree = ClassTree::from_text(BY_PARENT).unwrap();
    assert_eq!((tree.system.as_str(), tree.len()), ("TEST-1.0", 4));
    // A class whose parent is not in the list is at the top.
    assert_eq!(codes(&tree, &tree.roots), ["12-00", "99"]);
    let round = tree.find("120107").unwrap();
    assert_eq!(tree.path(round).iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Gadgets", "Blinkers", "Round blinkers"]);
    assert_eq!(tree.class(round), Some(PartClass { system: "TEST-1.0".into(), code: "12-01-07".into(), name: "Round blinkers".into() }));
    let levels = ClassTree::from_text("\u{feff}Level,Code,Name\n1,12-00,Gadgets\n2,12-01,Blinkers\n3,12-01-07,Round blinkers\n2,12-02,Buzzers\n1,99,Loose ends\n").unwrap();
    assert_eq!(codes(&levels, &levels.roots), ["12-00", "99"]);
    assert_eq!(codes(&levels, &levels.at(levels.roots[0]).unwrap().children), ["12-01", "12-02"]);
}

#[test]
fn classes_are_found_by_code_and_name() {
    let tree = ClassTree::from_text(BY_PARENT).unwrap();
    assert_eq!(codes(&tree, &tree.search("BLINK").collect::<Vec<_>>()), ["12-01", "12-01-07"]);
    assert_eq!(codes(&tree, &tree.search("1201").collect::<Vec<_>>()), ["12-01", "12-01-07"]);
    assert_eq!(tree.search("rocket").count(), 0);
    assert_eq!((tree.find("rocket"), tree.find("")), (None, None));
}

#[test]
fn a_tree_that_cannot_be_used_is_refused() {
    let refused = |text: &str| ClassTree::from_text(text).unwrap_err();
    // A class below itself, alone and beside good ones.
    assert!(refused("code;name;parent\n1;A;1\n").contains("above itself"));
    assert!(refused("code;name;parent\n9;Z;\n1;A;2\n2;B;3\n3;C;1\n").contains("above itself"));
    assert!(refused("code;name;parent\n1-1;A;\n11;B;\n").contains("twice"));
    assert!(refused("code;name;level\n1;A;first\n").contains("no number"));
    assert!(refused("code;name\n--;A\n").contains("no letter"));
    assert!(refused("number;title\n1;A\n").contains("columns"));
    assert!(!refused("").is_empty() && !refused("code;name\n").is_empty());
    assert!(refused(&format!("code;name\n1;{}\n", "x".repeat(MAX_TEXT + 1))).contains("longer"));
    let chain = |n: usize| (1..=n).fold("code;name;level\n".to_string(), |text, i| format!("{text}{i};N;{i}\n"));
    assert_eq!(ClassTree::from_text(&chain(MAX_LEVELS)).unwrap().len(), MAX_LEVELS);
    assert!(refused(&chain(MAX_LEVELS + 1)).contains("deeper"));
    assert!(refused(&format!("code;name\n{}", (0..=MAX_CLASSES).map(|i| format!("{i};N\n")).collect::<String>())).contains("more than"));
}

#[test]
fn a_catalog_brings_its_classes_along() {
    let group = |id: &str, name: &str, parent: &str| {
        format!("<CLASSIFICATION_GROUP><CLASSIFICATION_GROUP_ID>{id}</CLASSIFICATION_GROUP_ID><CLASSIFICATION_GROUP_NAME>{name}</CLASSIFICATION_GROUP_NAME><CLASSIFICATION_GROUP_PARENT_ID>{parent}</CLASSIFICATION_GROUP_PARENT_ID></CLASSIFICATION_GROUP>")
    };
    let system = |name: &str, groups: String| format!("<CLASSIFICATION_SYSTEM><CLASSIFICATION_SYSTEM_NAME>{name}</CLASSIFICATION_SYSTEM_NAME><CLASSIFICATION_SYSTEM_VERSION>2.0</CLASSIFICATION_SYSTEM_VERSION><CLASSIFICATION_GROUPS>{groups}</CLASSIFICATION_GROUPS></CLASSIFICATION_SYSTEM>");
    let text = format!("<BMECAT><T_NEW_CATALOG>{}{}</T_NEW_CATALOG></BMECAT>", system("OTHER", group("X1", "Odds", "")), system("TEST", group("12", "Gadgets", "") + &group("1201", "Blinkers", "12")));
    let root = crate::xml::parse(&text).unwrap();
    let tree = ClassTree::from_catalog(&root, "test").unwrap().unwrap();
    assert_eq!((tree.system.as_str(), codes(&tree, &tree.roots)), ("TEST-2.0", vec!["12".to_string()]));
    assert_eq!(ClassTree::from_text(&text).unwrap().system, "OTHER-2.0", "the first of the file");
    let none = crate::xml::parse("<BMECAT><T_NEW_CATALOG/></BMECAT>").unwrap();
    assert_eq!(ClassTree::from_catalog(&none, ""), Ok(None));
    let turning = crate::xml::parse(&format!("<BMECAT>{}</BMECAT>", system("TEST", group("1", "A", "2") + &group("2", "B", "1")))).unwrap();
    assert!(ClassTree::from_catalog(&turning, "").is_err());
}

#[test]
fn systems_are_compared_by_the_beginning_of_their_names() {
    assert!(in_system("TEST-1.0", "test") && in_system("anything", "") && !in_system("OTHER-1.0", "TEST"));
    assert!(in_system("ecl@ss-5.1", "ECLASS"));
}
