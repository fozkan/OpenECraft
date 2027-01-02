use super::*;

fn part() -> Part {
    Part { number: "A.1".into(), description: "Own text".into(), current: "10 A".into(), width: 45.0, accessories: vec!["A.2".into()], revision: 3, ..Default::default() }
}

#[test]
fn only_the_fields_that_differ_are_listed_and_taken() {
    let old = part();
    let new = Part { description: "Contactor".into(), current: "12 A".into(), width: 45.0, accessories: vec!["A.2".into(), "A.3".into()], revision: 7, ..part() };
    let found = differences(&old, &new);
    let rows: Vec<(&str, &str, &str)> = found.iter().map(|d| (d.field.as_str(), d.old.as_str(), d.new.as_str())).collect();
    assert_eq!(rows, [("accessories", "A.2", "A.2, A.3"), ("current", "10 A", "12 A"), ("description", "Own text", "Contactor")]);
    let some = taken(&old, &new, &["current".to_string()].into());
    assert_eq!((some.current.as_str(), some.description.as_str(), some.revision), ("12 A", "Own text", 7));
    let all = taken(&old, &new, &found.into_iter().map(|d| d.field).collect());
    assert_eq!(all, new);
    assert_eq!(taken(&old, &new, &BTreeSet::new()), old);
    assert!(differences(&old, &old).is_empty());
}

#[test]
fn a_value_that_was_removed_is_a_difference_and_goes() {
    let new = Part { current: String::new(), width: 0.0, accessories: Vec::new(), ..part() };
    let found = differences(&part(), &new);
    assert_eq!(found.iter().map(|d| d.field.as_str()).collect::<Vec<_>>(), ["accessories", "current", "width"]);
    assert_eq!(taken(&part(), &new, &found.into_iter().map(|d| d.field).collect()), new);
}
