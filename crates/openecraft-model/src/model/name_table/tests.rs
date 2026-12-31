use super::*;

fn table(pairs: &[(&str, u64)]) -> NameTable {
    pairs.iter().map(|(t, i)| (t.to_string(), *i)).collect()
}

#[test]
fn rows_and_tag_index_agree() {
    let mut t = table(&[("-K2", 20), ("-K1", 10)]);
    assert_eq!(t.keys().cloned().collect::<Vec<_>>(), ["-K1", "-K2"]);
    assert_eq!(t.tag_of(10), Some("-K1"));
    assert_eq!(t.row(20).map(|r| r.id), Some(20));
    t.insert("-K3".into(), 40);
    assert_eq!(t.tag_of(40), Some("-K3"));
    assert_eq!(t.len(), 3);
    t.insert("-K2".into(), 30);
    assert_eq!(t.tag_of(20), None);
    assert_eq!(t.get("-K2"), Some(&30));
    assert_eq!(t.rows().len(), t.len());
}

#[test]
fn rename_keeps_the_id() {
    let mut t = table(&[("-K1", 10)]);
    assert_eq!(t.rename("-K1", "-K9"), Some(10));
    assert_eq!(t.get("-K9"), Some(&10));
    assert_eq!(t.tag_of(10), Some("-K9"));
    assert_eq!(t.rename("-K1", "-K5"), None);
}

#[test]
fn retain_remove_and_entry_keep_rows() {
    let mut t = table(&[("-A", 1), ("-B", 2), ("-C", 3)]);
    t.retain(|tag, _| tag != "-B");
    assert_eq!(t.remove("-C"), Some(3));
    assert_eq!(*t.entry("-A".into()).or_insert(9), 1);
    assert_eq!(*t.entry("-D".into()).or_insert(4), 4);
    assert_eq!(t.rows().iter().map(|r| r.id).collect::<Vec<_>>(), [1, 4]);
}

#[test]
fn serde_is_the_map_by_tag() {
    let t = table(&[("-K1", 10), ("-K2", 20)]);
    let json = serde_json::to_string(&t).unwrap();
    assert_eq!(json, r#"{"-K1":10,"-K2":20}"#);
    assert_eq!(serde_json::from_str::<NameTable>(&json).unwrap(), t);
}

#[test]
fn a_swap_of_two_ids_goes_through_the_state_with_one_id_twice() {
    let mut t = table(&[("-K1", 11), ("-K2", 12)]);
    t.insert("-K1".into(), 12);
    assert_eq!((t.get("-K1"), t.get("-K2")), (Some(&12), Some(&12)));
    t.insert("-K2".into(), 11);
    assert_eq!((t.tag_of(11), t.tag_of(12)), (Some("-K2"), Some("-K1")));
    assert_eq!(t.rows().len(), 2);
}

#[test]
fn a_clone_shares_the_names_until_one_changes() {
    let first = table(&[("-K1", 10), ("-K2", 20), ("-K3", 30)]);
    let mut now = first.clone();
    now.retain(|_, _| true);
    assert_eq!((now.remove("-K9"), now.rename("-K9", "-K8")), (None, None));
    assert!(Arc::ptr_eq(&first.tags, &now.tags) && Arc::ptr_eq(&first.rows, &now.rows), "nothing changed, nothing copied");
    now.rename("-K2", "-F2");
    now.retain(|tag, _| tag != "-K3");
    assert_eq!((first.tag_of(20), first.tag_of(30), first.len()), (Some("-K2"), Some("-K3"), 3));
    assert_eq!((now.tag_of(20), now.tag_of(30), now.get("-K2"), now.len()), (Some("-F2"), None, None, 2));
    assert!(Arc::ptr_eq(&first.rows[&10], &now.rows[&10]), "the other rows stay shared");
}

#[test]
fn a_row_with_a_name_is_the_device_of_the_tag() {
    // What `Project::bind_devices` reads of a bound page: the row of the id alone, without a search for the tag.
    let agree = |t: &NameTable| t.rows().iter().all(|r| t.get(r.verbatim.as_str()) == Some(&r.id));
    let mut t = table(&[("-K1", 11), ("-K2", 12), ("-K3", 13)]);
    t.insert("-K1".into(), 12);
    assert!(agree(&t), "one id twice");
    t.remove("-K1");
    assert!(agree(&t) && t.get("-K2") == Some(&12) && t.tag_of(12).is_none(), "its row went with the tag set last");
    t.insert("-K2".into(), 13);
    t.rename("-K3", "-K4");
    t.insert("-K5".into(), 12);
    assert!(agree(&t));
}
