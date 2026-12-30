use super::*;
use crate::sample::{demo_project, example, EXAMPLES};
use crate::storage::{canonical, join, split};
use serde_json::{json, Value};

fn run(files: &Files) -> Vec<Finding> {
    check(files, || Some(join(files).map(|(prj, _)| prj)))
}

/// `text` with both sides of a merge conflict of git, as a merge leaves it.
fn conflicted(text: &[u8]) -> Vec<u8> {
    [b"<<<<<<< ours\n".as_slice(), text, b"=======\n", text, b">>>>>>> theirs\n"].concat()
}

/// The findings of one kind, as `file:line`.
fn of(found: &[Finding], problem: Problem) -> Vec<String> {
    found.iter().filter(|f| f.problem == problem).map(|f| format!("{}:{}", f.file, f.line)).collect()
}

fn sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort();
    list
}

/// The demo with its first pages in a section and in `=PLANT+CAB1`.
fn demo() -> Files {
    let mut prj = demo_project();
    let id = prj.new_id();
    prj.sections.push(crate::model::Section { id, number: "1".into(), description: "Power".into(), ..Default::default() });
    for pg in prj.pages.iter_mut().take(3) {
        pg.section = id;
        pg.function = "PLANT".into();
        pg.location = "CAB1".into();
    }
    prj.sync_device_ids();
    split(&prj).unwrap()
}

fn read(files: &Files, path: &str) -> Value {
    serde_json::from_slice(&files[path]).unwrap()
}

fn write(files: &mut Files, path: &str, value: &Value) {
    files.insert(path.to_string(), canonical(value).unwrap());
}

/// The line (from 1) of the first line of `path` that holds `text`.
fn line_of(files: &Files, path: &str, text: &str) -> usize {
    String::from_utf8_lossy(&files[path]).lines().position(|l| l.contains(text)).unwrap_or_else(|| panic!("{text} not in {path}")) + 1
}

fn file_with(files: &Files, prefix: &str) -> String {
    files.keys().find(|name| name.starts_with(prefix) && !name.ends_with("order.json")).unwrap_or_else(|| panic!("no file {prefix}")).clone()
}

fn first_page(files: &Files) -> String {
    files.keys().find(|name| page_stem(name).is_some()).unwrap().clone()
}

/// The page files with symbols and wires.
fn drawn_pages(files: &Files) -> Vec<String> {
    let drawn = |name: &&String| page_stem(name).is_some() && ["symbols", "wires"].iter().all(|key| read(files, name)[key].as_array().is_some_and(|list| !list.is_empty()));
    files.keys().filter(drawn).cloned().collect()
}

#[test]
fn the_demo_and_the_examples_have_no_findings() {
    let mut projects = vec![("demo".to_string(), demo_project())];
    projects.extend(EXAMPLES.iter().map(|e| (e.key.to_string(), example(e.key).unwrap())));
    for (key, prj) in projects {
        let files = split(&prj).unwrap();
        assert_eq!(run(&files), vec![], "{key}");
    }
    assert_eq!(run(&demo()), vec![]);
}

#[test]
fn files_that_do_not_parse_are_named_with_their_line() {
    let mut files = demo();
    let page = first_page(&files);
    files.insert(page.clone(), b"{\n  \"id\": 2,\n  \"name\" \"x\"\n}\n".to_vec());
    files.insert("data/forms.json".into(), b"{\n<<<<<<< ours\n  \"a\": 1\n=======\n  \"a\": 2\n>>>>>>> theirs\n}\n".to_vec());
    let mut opened = false;
    // The index too, with a mark without the name of its side.
    let index = files[INDEX].clone();
    files.insert(INDEX.into(), [b"{\n".as_slice(), b"=======\n", &index[2..]].concat());
    let found = check(&files, || {
        opened = true;
        Some(join(&files).map(|(prj, _)| prj))
    });
    assert_eq!(of(&found, Problem::Parse), sorted(vec!["data/forms.json:2".to_string(), format!("{INDEX}:2"), format!("{page}:3")]));
    assert!(!opened, "a project with a file that does not parse is not opened");
    assert_eq!(parse_problem("demo.oecproj", b"{\n<<<<<<<\n}\n").map(|f| (f.file, f.line)), Some(("demo.oecproj".to_string(), 2)));
    assert_eq!(parse_problem("demo.oecproj", b"{\"layout\": 3}"), None);
    // The library is parsed too.
    let mut files = demo();
    files.insert("library/general/symbol.order.json".into(), b"[\n  \"a\",\n".to_vec());
    assert_eq!(of(&run(&files), Problem::Parse), vec!["library/general/symbol.order.json:3"]);
}

#[test]
fn a_project_that_does_not_open_is_named_at_its_index() {
    let files = demo();
    // The position serde gives is one in the project joined from the files, not in the index.
    let found = check(&files, || Some(Err("broken: invalid type: string \"x\" at line 1 column 482113".into())));
    assert_eq!(of(&found, Problem::Parse), vec![format!("{INDEX}:1")]);
    assert!(found[0].message.contains("broken") && !found[0].message.contains("column"), "{}", found[0].message);
    // A project the caller cannot read names nothing more.
    assert_eq!(check(&files, || None), vec![]);
}

#[test]
fn a_reference_into_a_file_that_does_not_parse_is_not_followed() {
    let mut files = demo();
    // Without their rows and enclosures, the files name rows and enclosures that are missing.
    let mut emptied = files.clone();
    let mut structures = read(&emptied, STRUCTURES);
    structures["segments"] = json!([]);
    write(&mut emptied, STRUCTURES, &structures);
    let mut layout = read(&emptied, LAYOUT_FILE);
    layout["enclosures"] = json!([]);
    write(&mut emptied, LAYOUT_FILE, &layout);
    assert!(!of(&run(&emptied), Problem::MissingObject).is_empty());
    // With both sides of a conflict in them they may still hold them: only the files are named.
    let cables = file_with(&files, "data/cables/0.");
    for name in [STRUCTURES, LAYOUT_FILE, cables.as_str()] {
        let text = conflicted(&files[name]);
        files.insert(name.to_string(), text);
    }
    let found = run(&files);
    assert_eq!(sorted(of(&found, Problem::Parse)), sorted(vec![format!("{cables}:1"), format!("{LAYOUT_FILE}:1"), format!("{STRUCTURES}:1")]), "{found:?}");
    assert!(found.iter().all(|f| f.problem == Problem::Parse), "{found:?}");
}

#[test]
fn malformed_ids_are_named() {
    let mut files = demo();
    // A key of a group file that is no ID, and a record whose ID is not its key.
    let cables = file_with(&files, "data/cables/0.");
    let text = String::from_utf8(files[&cables].clone()).unwrap();
    let key = text.lines().nth(1).unwrap().trim().split('"').nth(1).unwrap().to_string();
    // A key with a line break: the finding stays one line.
    files.insert(cables.clone(), text.replacen(&format!("\"{key}\""), "\"0.x\\npages/1.json:1: fake\"", 1).into_bytes());
    let harnesses = file_with(&files, "data/harnesses/0.");
    let mut group = read(&files, &harnesses);
    let (hkey, record) = group.as_object_mut().unwrap().iter_mut().next().unwrap();
    let mismatched = parse_id_key(hkey).unwrap() + 1;
    record["id"] = json!(mismatched);
    write(&mut files, &harnesses, &group);
    // An ID written as a fraction and one below zero.
    let page = drawn_pages(&files)[0].clone();
    let mut pg = read(&files, &page);
    pg["symbols"][0]["id"] = json!(2.5);
    pg["wires"][0]["id"] = json!(-4);
    write(&mut files, &page, &pg);
    // IDs written as texts or `true`: of a page, an item of a page, the section of a page, a record.
    let other = drawn_pages(&files)[1].clone();
    let mut pg = read(&files, &other);
    pg["id"] = json!("140737488355330");
    pg["symbols"][0]["id"] = json!("5");
    pg["section"] = json!(true);
    write(&mut files, &other, &pg);
    let mut group = read(&files, &harnesses);
    group[id_key(objectid::make(0, 99_999))] = json!({ "id": "7", "name": "W9" });
    write(&mut files, &harnesses, &group);
    let found = run(&files);
    let expected = vec![
        format!("{cables}:2"),
        format!("{harnesses}:{}", line_of(&files, &harnesses, "\"id\": \"7\"")),
        format!("{harnesses}:{}", line_of(&files, &harnesses, &format!("\"id\": {mismatched}"))),
        format!("{page}:{}", line_of(&files, &page, "2.5")),
        format!("{page}:{}", line_of(&files, &page, "-4")),
        format!("{other}:{}", line_of(&files, &other, "140737488355330")),
        format!("{other}:{}", line_of(&files, &other, "\"id\": \"5\"")),
        format!("{other}:{}", line_of(&files, &other, "\"section\": true")),
    ];
    assert_eq!(sorted(of(&found, Problem::MalformedId)), sorted(expected), "{found:?}");
    assert!(found.iter().all(|f| !f.message.contains('\n')), "{found:?}");
    assert!(found.iter().any(|f| f.message.contains("\"0.x\\npages/1.json:1: fake\"")), "{found:?}");
    assert!(found.iter().any(|f| f.message.contains("\"140737488355330\"")), "{found:?}");
}

#[test]
fn an_id_used_twice_is_named_at_each_place() {
    let mut files = demo();
    let pages = drawn_pages(&files);
    let (mut a, b) = (read(&files, &pages[0]), read(&files, &pages[1]));
    let id = b["symbols"][0]["id"].as_u64().unwrap();
    a["symbols"][0]["id"] = json!(id);
    write(&mut files, &pages[0], &a);
    let found = run(&files);
    let line = |page: &str| format!("{page}:{}", line_of(&files, page, &format!("\"id\": {id},")));
    assert_eq!(sorted(of(&found, Problem::DuplicateId)), sorted(vec![line(&pages[0]), line(&pages[1])]), "{found:?}");
    assert!(found.iter().filter(|f| f.problem == Problem::DuplicateId).all(|f| f.message.contains(&id_key(id))));
    // A property number equal to the ID is no place of it.
    let places = sorted(vec![line(&pages[0]), line(&pages[1])]);
    let prj = join(&files).unwrap().0;
    write(&mut files, PROPERTY_DB, &json!({ "formats": [{ "bindings": [{ "start": 0, "end": 1, "id": id }] }] }));
    let found = check(&files, || Some(Ok(prj)));
    assert_eq!(sorted(of(&found, Problem::DuplicateId)), places, "{found:?}");
}

#[test]
fn references_to_missing_objects_are_named() {
    let mut files = demo();
    let page = first_page(&files);
    let mut pg = read(&files, &page);
    pg["section"] = json!(9001);
    pg["function"] = json!({ "id": 9002 });
    write(&mut files, &page, &pg);
    // The index names a page without a file, the order of the cables a cable no group file holds.
    let mut index = read(&files, INDEX);
    index["pages"].as_array_mut().unwrap().push(json!("9003"));
    write(&mut files, INDEX, &index);
    let mut order = read(&files, "data/cables/order.json");
    order.as_array_mut().unwrap().push(json!("0.9004"));
    write(&mut files, "data/cables/order.json", &order);
    // Graphics of a page that has no file.
    files.insert(graphics::path(9005), b"{}\n".to_vec());
    // A drilling pattern and a model view of an enclosure, an installation plan of a level.
    let others: Vec<String> = drawn_pages(&files).into_iter().filter(|other| *other != page).take(3).collect();
    let kinds = [("Drilling", 9006), ("Model", 9007), ("InstallationPlan", 9008)];
    for (other, (kind, id)) in others.iter().zip(kinds) {
        let mut pg = read(&files, other);
        pg["kind"] = json!({ kind: id });
        write(&mut files, other, &pg);
    }
    assert_eq!(others.len(), 3);
    let found = run(&files);
    let mut expected: Vec<String> = others.iter().zip(kinds).map(|(other, (_, id))| format!("{other}:{}", line_of(&files, other, &id.to_string()))).collect();
    expected.extend([
        format!("data/cables/order.json:{}", line_of(&files, "data/cables/order.json", "0.9004")),
        format!("{}:1", graphics::path(9005)),
        format!("{page}:{}", line_of(&files, &page, "9002")),
        format!("{page}:{}", line_of(&files, &page, "9001")),
        format!("{INDEX}:{}", line_of(&files, INDEX, "9003")),
    ]);
    assert_eq!(sorted(of(&found, Problem::MissingObject)), sorted(expected), "{found:?}");
}

#[test]
fn references_of_the_panel_layout_are_checked() {
    let mut files = demo();
    let mut layout = read(&files, LAYOUT_FILE);
    let enclosure = &mut layout["enclosures"][0];
    enclosure["bayed_to"] = json!(9101);
    enclosure["items"][0]["mounted_on"] = json!(9102);
    write(&mut files, LAYOUT_FILE, &layout);
    let found = run(&files);
    let expected = vec![format!("{LAYOUT_FILE}:{}", line_of(&files, LAYOUT_FILE, "9101")), format!("{LAYOUT_FILE}:{}", line_of(&files, LAYOUT_FILE, "9102"))];
    assert_eq!(sorted(of(&found, Problem::MissingObject)), sorted(expected), "{found:?}");
}

#[test]
fn a_constraint_may_outlive_its_item_but_names_it_by_a_number() {
    let mut files = demo();
    let mut layout = read(&files, LAYOUT_FILE);
    layout["enclosures"][0]["constraints"] = json!([{ "id": 9103, "kind": "fix", "refs": [{ "item": 9104, "point": "origin" }], "at": [0.0, 0.0, 0.0], "driving": true }]);
    write(&mut files, LAYOUT_FILE, &layout);
    assert_eq!(of(&run(&files), Problem::MissingObject), Vec::<String>::new());
    layout["enclosures"][0]["constraints"][0]["refs"][0]["item"] = json!("9104");
    write(&mut files, LAYOUT_FILE, &layout);
    assert_eq!(of(&run(&files), Problem::MalformedId).len(), 1);
}

#[test]
fn a_routing_rule_may_outlive_its_duct_but_names_it_by_a_number() {
    let mut files = demo();
    let mut layout = read(&files, LAYOUT_FILE);
    layout["route_rules"] = json!([{ "id": 9103, "applies_to": { "Wire": "-K1:2|-X1:1" }, "steps": [{ "take": "Through", "object": 9104 }] }]);
    write(&mut files, LAYOUT_FILE, &layout);
    assert_eq!(of(&run(&files), Problem::MissingObject), Vec::<String>::new());
    layout["route_rules"][0]["steps"][0]["object"] = json!("9104");
    write(&mut files, LAYOUT_FILE, &layout);
    assert_eq!(of(&run(&files), Problem::MalformedId).len(), 1);
}

#[test]
fn ids_of_a_client_without_its_file_are_named() {
    let mut files = demo();
    let path = file_with(&files, "data/cables/0.");
    let group = read(&files, &path);
    let id = objectid::make(3, 5);
    let mut moved = group.as_object().unwrap().values().next().unwrap().clone();
    moved["id"] = json!(id);
    let own = group_path("data/cables", id);
    write(&mut files, &own, &json!({ id_key(id): moved }));
    files.remove(&path);
    write(&mut files, "data/cables/order.json", &json!([id_key(id)]));
    let found = run(&files);
    assert_eq!(of(&found, Problem::ClientWithoutFile), vec![format!("{own}:{}", line_of(&files, &own, "\"id\":"))], "{found:?}");
    assert!(found.iter().any(|f| f.problem == Problem::ClientWithoutFile && f.message.contains("client 3") && f.message.contains("(1 ")), "{found:?}");
    // With its file the client is known.
    write(&mut files, "data/clients/3.json", &json!({ "number": 3, "name": "working copy" }));
    assert_eq!(of(&run(&files), Problem::ClientWithoutFile), Vec::<String>::new());
}

#[test]
fn a_group_file_named_after_a_client_without_its_file_is_named() {
    let mut files = demo();
    // The records of client 0 in a file named after client 3: they belong elsewhere, and the
    // name is of a client without its file, though no ID is one of it.
    let path = file_with(&files, "data/cables/0.");
    let content = files.remove(&path).unwrap();
    files.insert("data/cables/3.0-99.json".into(), content);
    let found = run(&files);
    let named: Vec<&Finding> = found.iter().filter(|f| f.problem == Problem::ClientWithoutFile).collect();
    assert_eq!(named.len(), 1, "{found:?}");
    assert_eq!((named[0].file.as_str(), named[0].line), ("data/cables/3.0-99.json", 1));
    assert!(named[0].message.contains("named after client 3"), "{}", named[0].message);
    assert!(!of(&found, Problem::WrongFile).is_empty(), "{found:?}");
}

#[test]
fn records_in_the_wrong_file_are_named() {
    let mut files = demo();
    // A page file under another page's name.
    let page = first_page(&files);
    let content = files.remove(&page).unwrap();
    files.insert("pages/9201.json".into(), content);
    let mut index = read(&files, INDEX);
    let stem = page_stem(&page).unwrap().to_string();
    for item in index["pages"].as_array_mut().unwrap() {
        if *item == json!(stem) {
            *item = json!("9201");
        }
    }
    write(&mut files, INDEX, &index);
    // A device in the group file of another range.
    let device = file_with(&files, "data/devices/0.");
    let other = "data/devices/0.9984-9999.json".to_string();
    let content = files.remove(&device).unwrap();
    files.insert(other.clone(), content);
    // A cable in the group file of another range.
    let cables = file_with(&files, "data/cables/0.");
    let content = files.remove(&cables).unwrap();
    files.insert("data/cables/0.9984-9999.json".into(), content);
    // A part in the file of another number, a client in the file of another number.
    let part = file_with(&files, "data/parts/");
    let content = files.remove(&part).unwrap();
    files.insert("data/parts/GEN/OTHER.json".into(), content);
    let client = read(&files, "data/clients/0.json");
    files.remove("data/clients/0.json");
    write(&mut files, "data/clients/7.json", &client);
    let found = run(&files);
    // Every row of the moved group file.
    let rows: Vec<String> = Reader::read(&files[&other]).unwrap().members().iter().map(|(_, line, _)| format!("{other}:{line}")).collect();
    assert!(rows.len() > 1, "{rows:?}");
    let mut expected = vec![
        format!("pages/9201.json:{}", line_of(&files, "pages/9201.json", "\"id\":")),
        "data/cables/0.9984-9999.json:2".to_string(),
        format!("data/parts/GEN/OTHER.json:{}", line_of(&files, "data/parts/GEN/OTHER.json", "\"number\":")),
        format!("data/clients/7.json:{}", line_of(&files, "data/clients/7.json", "\"number\":")),
    ];
    expected.extend(rows);
    assert_eq!(sorted(of(&found, Problem::WrongFile)), sorted(expected), "{found:?}");
}

#[test]
fn the_reader_keeps_the_lines_of_keys_and_values() {
    let text = b"{\"a\": 1,\n  \"b\": [\n    {\"id\": 7, \"x\": \"q\\\"}\"},\n    2\n  ],\n  \"c\": {}\n}\n";
    let tree = Reader::read(text).unwrap();
    assert_eq!(node_line(&tree, "b"), 2);
    let list = items(tree.get("b").unwrap());
    assert_eq!((list[0].line, list[1].line), (3, 4));
    assert_eq!(list[0].get("x").and_then(Node::text), Some("q\"}"));
    assert_eq!(numbers(list[0].get("id").unwrap()), vec![(3, 7)]);
    assert_eq!(node_line(&tree, "c"), 6);
}

#[test]
fn a_file_that_is_no_utf_8_or_holds_a_lone_surrogate_is_named_and_not_followed() {
    for (bad, what) in [(b"S\xfcd".as_slice(), "a byte of a code page"), (b"\\ud800".as_slice(), "a lone surrogate")] {
        let mut files = demo();
        let text = files[STRUCTURES].clone();
        // Into the first text of the file.
        let at = text.windows(4).position(|w| w == b"\": \"").unwrap_or_else(|| panic!("{what}")) + 4;
        files.insert(STRUCTURES.into(), [&text[..at], bad, &text[at..]].concat());
        let line = text[..at].iter().filter(|b| **b == b'\n').count() + 1;
        let found = run(&files);
        assert_eq!(found.iter().map(|f| (f.file.as_str(), f.line, f.problem)).collect::<Vec<_>>(), vec![(STRUCTURES, line, Problem::Parse)], "{what}: {found:?}");
    }
}

#[test]
fn a_problem_named_already_is_not_named_again_as_a_project_that_does_not_open() {
    let mut files = demo();
    let mut index = read(&files, INDEX);
    index["pages"].as_array_mut().unwrap().push(json!("9301"));
    write(&mut files, INDEX, &index);
    let found = run(&files);
    assert_eq!(found.iter().map(|f| (f.file.as_str(), f.problem)).collect::<Vec<_>>(), vec![(INDEX, Problem::MissingObject)], "{found:?}");
}

#[test]
fn clients_listed_whole_have_their_file() {
    let mut files = demo();
    let path = file_with(&files, "data/cables/0.");
    let group = read(&files, &path);
    let id = objectid::make(3, 5);
    let mut moved = group.as_object().unwrap().values().next().unwrap().clone();
    moved["id"] = json!(id);
    let own = group_path("data/cables", id);
    write(&mut files, &own, &json!({ id_key(id): moved }));
    files.remove(&path);
    write(&mut files, "data/cables/order.json", &json!([id_key(id)]));
    assert_eq!(of(&run(&files), Problem::ClientWithoutFile).len(), 1);
    let client = read(&files, "data/clients/0.json");
    write(&mut files, "data/clients.json", &json!([client, { "number": 3, "name": "working copy" }]));
    assert_eq!(of(&run(&files), Problem::ClientWithoutFile), Vec::<String>::new());
}

#[test]
fn a_key_written_twice_is_named_at_its_second_place() {
    let mut files = demo();
    let device = file_with(&files, "data/devices/");
    let text = String::from_utf8(files[&device].clone()).unwrap();
    let first = text.lines().nth(1).unwrap().trim().split('"').nth(1).unwrap().to_string();
    files.insert(device.clone(), format!("{{\n  {}: {{}},\n{}", serde_json::to_string(&first).unwrap(), &text[2..]).into_bytes());
    let found = run(&files);
    assert_eq!(of(&found, Problem::DuplicateId), vec![format!("{device}:3")], "{found:?}");
    assert!(found.iter().any(|f| f.message.contains(&serde_json::to_string(&first).unwrap())), "{found:?}");
    // Elsewhere the reader refuses the file.
    let mut files = demo();
    let page = first_page(&files);
    let text = String::from_utf8(files[&page].clone()).unwrap();
    files.insert(page.clone(), text.replacen("{\n", "{\n  \"zz\": 1,\n  \"zz\": 2,\n", 1).into_bytes());
    assert_eq!(of(&run(&files), Problem::Parse), vec![format!("{page}:3")]);
}

#[test]
fn ids_of_a_graphics_file_and_the_panel_layout_written_as_texts_are_named() {
    let mut files = demo();
    let page = first_page(&files);
    let graphics = format!("pages/{}{}", page_stem(&page).unwrap(), graphics::EXT);
    files.insert(graphics.clone(), b"{\n  \"shapes\": [\n    {\n      \"id\": \"5\",\n      \"kind\": \"Line\"\n    }\n  ]\n}\n".to_vec());
    let mut layout = read(&files, LAYOUT_FILE);
    layout["enclosures"][0]["id"] = json!("6");
    write(&mut files, LAYOUT_FILE, &layout);
    let found = run(&files);
    let expected = vec![format!("{graphics}:4"), format!("{LAYOUT_FILE}:{}", line_of(&files, LAYOUT_FILE, "\"id\": \"6\""))];
    assert_eq!(sorted(of(&found, Problem::MalformedId)), sorted(expected), "{found:?}");
}

#[test]
fn an_item_of_a_page_at_its_defaults_is_no_reference_to_a_row() {
    let mut files = demo();
    let page = drawn_pages(&files)[0].clone();
    let mut pg = read(&files, &page);
    let id = objectid::make(0, 99_998);
    pg["texts"] = json!([{ "id": id }]);
    write(&mut files, &page, &pg);
    let found = run(&files);
    assert_eq!(of(&found, Problem::MissingObject), Vec::<String>::new(), "{found:?}");
    // Its ID is one of the page: used twice, it is named at its line.
    let other = drawn_pages(&files)[1].clone();
    let mut pg = read(&files, &other);
    pg["texts"] = json!([{ "id": id }]);
    write(&mut files, &other, &pg);
    let found = run(&files);
    let line = |page: &str| format!("{page}:{}", line_of(&files, page, &format!("\"id\": {id}")));
    assert_eq!(sorted(of(&found, Problem::DuplicateId)), sorted(vec![line(&page), line(&other)]), "{found:?}");
}

#[test]
fn a_file_name_stays_one_line_that_reads_as_written() {
    assert_eq!(one_line("data/a\u{2028}b\u{202E}c\nd.json"), "data/a\\u{2028}b\\u{202e}c\\nd.json");
    assert_eq!(one_line("data/Gerät.json"), "data/Gerät.json");
}

#[test]
fn a_byte_order_mark_and_utf_16_are_named() {
    let mut files = demo();
    let page = first_page(&files);
    let text = files[&page].clone();
    files.insert(page.clone(), [&[0xEF, 0xBB, 0xBF][..], &text].concat());
    let found = run(&files);
    assert_eq!(of(&found, Problem::Parse), vec![format!("{page}:1")]);
    assert!(found[0].message.contains("byte order mark"), "{found:?}");
    let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(String::from_utf8(text).unwrap().encode_utf16().flat_map(u16::to_le_bytes)).collect();
    files.insert(page.clone(), utf16);
    let found = run(&files);
    assert!(found.len() == 1 && found[0].message.contains("UTF-16"), "{found:?}");
}

#[test]
fn json_of_another_form_than_the_reader_takes_is_named_in_its_file() {
    let mut files = demo();
    let order = files.keys().find(|n| n.starts_with("data/") && n.ends_with("/order.json")).unwrap().clone();
    files.insert(order.clone(), b"[\n  1\n]\n".to_vec());
    let found = run(&files);
    assert_eq!(found.iter().map(|f| (f.file.as_str(), f.line, f.problem)).collect::<Vec<_>>(), vec![(order.as_str(), 2, Problem::Parse)], "{found:?}");
}

#[test]
fn a_record_file_of_layout_4_names_no_client_and_its_order_entry_is_known() {
    let mut files = demo();
    let path = file_with(&files, "data/cables/0.");
    let group = read(&files, &path);
    let (key, record) = group.as_object().unwrap().iter().next().map(|(k, v)| (k.clone(), v.clone())).unwrap();
    let id = parse_id_key(&key).unwrap();
    let mut rest = group.as_object().unwrap().clone();
    rest.remove(&key);
    write(&mut files, &path, &serde_json::Value::Object(rest));
    // As layout 4 wrote it: data/cables/<x>/<id>.json, named in the order by its plain number.
    let old = format!("data/cables/1/{}.json", objectid::counter_of(id));
    write(&mut files, &old, &record);
    let mut order = read(&files, "data/cables/order.json");
    for item in order.as_array_mut().unwrap() {
        if *item == json!(key) {
            *item = json!(objectid::counter_of(id).to_string());
        }
    }
    write(&mut files, "data/cables/order.json", &order);
    let found = run(&files);
    assert_eq!(of(&found, Problem::ClientWithoutFile), Vec::<String>::new(), "{found:?}");
    assert_eq!(of(&found, Problem::MissingObject), Vec::<String>::new(), "{found:?}");
}

#[test]
fn a_page_in_a_subfolder_of_the_pages_is_checked() {
    let mut files = demo();
    let page = first_page(&files);
    let moved = format!("pages/old/{}", page.strip_prefix("pages/").unwrap());
    let mut pg = read(&files, &page);
    pg["section"] = json!(objectid::make(0, 99_997));
    files.remove(&page);
    write(&mut files, &moved, &pg);
    let found = run(&files);
    assert_eq!(of(&found, Problem::WrongFile), vec![format!("{moved}:{}", line_of(&files, &moved, "\"id\":"))], "{found:?}");
    assert_eq!(of(&found, Problem::MissingObject).iter().filter(|f| f.starts_with(&moved)).count(), 1, "{found:?}");
}

#[test]
fn the_records_importers_keep_are_no_objects_of_the_project() {
    let mut files = demo();
    write(&mut files, "data/import_sources/x.json", &json!({ "x": [{ "id": -1, "name": "X" }, { "id": 123_456_789_012_345_678u64, "type": "net" }] }));
    let found = run(&files);
    assert_eq!(of(&found, Problem::MalformedId), Vec::<String>::new(), "{found:?}");
    assert_eq!(of(&found, Problem::ClientWithoutFile), Vec::<String>::new(), "{found:?}");
}

#[test]
fn a_client_number_that_is_no_whole_number_names_no_file() {
    let mut files = demo();
    files.insert("data/clients/0.json".into(), b"{\n  \"number\": 0.0\n}\n".to_vec());
    assert_eq!(of(&run(&files), Problem::WrongFile), Vec::<String>::new());
}

#[test]
fn ids_written_as_texts_are_named_in_the_index_and_the_structures() {
    let mut files = demo();
    let mut index = read(&files, INDEX);
    index["project"]["sections"][0]["id"] = json!("5");
    write(&mut files, INDEX, &index);
    let found = run(&files);
    assert!(of(&found, Problem::MalformedId).contains(&format!("{INDEX}:{}", line_of(&files, INDEX, "\"id\": \"5\""))), "{found:?}");
    let mut files = demo();
    let mut rows = read(&files, STRUCTURES);
    rows["segments"][0]["id"] = json!("6");
    write(&mut files, STRUCTURES, &rows);
    let found = run(&files);
    assert!(of(&found, Problem::MalformedId).contains(&format!("{STRUCTURES}:{}", line_of(&files, STRUCTURES, "\"id\": \"6\""))), "{found:?}");
}

#[test]
fn texts_of_digits_are_no_malformed_ids_where_the_kind_has_text_ids() {
    // A harness node named by people, a device description keyed by its part number.
    let mut prj = demo_project();
    prj.harnesses[0].nodes.push(crate::model::harness::Node { id: 9001, name: "1".into(), ..Default::default() });
    prj.plc.descriptions.push(crate::model::devdesc::DeviceDescription { id: "2702783".into(), name: "Bus coupler".into(), ..Default::default() });
    let files = split(&prj).unwrap();
    assert_eq!(run(&files), vec![]);
}

#[test]
fn values_the_schema_of_their_kind_does_not_allow_are_named_at_their_line() {
    let page = json!({
        "$defs": { "id": { "type": "number", "minimum": 1 } },
        "type": "object",
        "required": ["id", "name"],
        "properties": {
            "id": { "$ref": "#/$defs/id" },
            "kind": { "enum": ["Schematic", "Cover"] },
            "date": { "type": "string", "pattern": "^[0-9]{4}$" },
            "items": { "type": "array", "items": { "anyOf": [{ "type": "number" }, { "type": "object", "properties": { "x": { "type": "number" } }, "additionalProperties": false }] } },
        },
        "patternProperties": { "^n[0-9]$": { "type": "boolean" } },
    });
    let schemas: BTreeMap<String, Value> = [("page".to_string(), page)].into();
    let text = "{\n  \"id\": 0,\n  \"kind\": \"Other\",\n  \"date\": \"20x4\",\n  \"items\": [1, { \"x\": \"a\" }, { \"y\": 2 }, \"t\"],\n  \"n1\": 3\n}\n";
    let mut files = Files::new();
    files.insert("pages/7.json".into(), text.as_bytes().to_vec());
    // A file without a kind and one that does not parse are not matched.
    files.insert("data/notes.txt".into(), b"x".to_vec());
    files.insert("pages/8.json".into(), b"{".to_vec());
    let found = schema_findings(&files, &schemas);
    let lines: Vec<(usize, &str)> = found.iter().map(|f| (f.line, f.message.as_str())).collect();
    assert!(found.iter().all(|f| f.file == "pages/7.json" && f.problem == Problem::Schema), "{found:?}");
    for (line, part) in [(1, "lacks the key \"name\""), (2, "\"/id\" is less than 1"), (3, "\"/kind\" is none of the values"), (4, "\"/date\" does not match"), (5, "\"/items/1/x\" is string"), (5, "has the key \"y\""), (5, "\"/items/3\" is string"), (6, "\"/n1\" is integer")] {
        assert!(lines.iter().any(|(l, m)| *l == line && m.contains(part)), "{part} at {line}: {lines:?}");
    }
    assert_eq!(found.len(), 8, "{lines:?}");

    // Every file of the demo, as a split project, matches the schemas learnt from it.
    let prj = demo_project();
    let demo: Files = split(&prj).unwrap();
    let learnt = crate::storage::schema::values(demo.iter().map(|(n, c)| (n.as_str(), c.as_slice())), &prj).unwrap();
    assert_eq!(schema_findings(&demo, &learnt), vec![]);
    // A text where the demo's pages hold a number.
    let mut broken = demo.clone();
    let name = first_page(&broken);
    let mut v = read(&broken, &name);
    v["id"] = json!("x");
    write(&mut broken, &name, &v);
    assert!(schema_findings(&broken, &learnt).iter().any(|f| f.file == name && f.message.contains("\"/id\"")), "{:?}", schema_findings(&broken, &learnt));
}

/// The findings of one file against the schemas learnt from `samples`.
fn matched(samples: &[(&str, &str)], name: &str, text: &str) -> Vec<Finding> {
    let schemas = crate::storage::schema::values(samples.iter().map(|(name, text)| (*name, text.as_bytes())), &Project::default()).unwrap();
    schema_findings(&Files::from([(name.to_string(), text.as_bytes().to_vec())]), &schemas)
}

#[test]
fn a_group_file_is_named_by_its_wrong_values_not_as_another_form() {
    let sample = ("data/cables/0.0-15.json", r#"{"0.3": {"id": 3, "name": "W1", "length": 2}}"#);
    let found = matched(&[sample], sample.0, r#"{"0.3": {"id": 3, "name": 1, "length": "x"}}"#);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().any(|f| f.message.contains("\"/0.3/name\"")) && found.iter().any(|f| f.message.contains("\"/0.3/length\"")), "{found:?}");
}

#[test]
fn property_values_are_matched_without_samples() {
    let name = "data/property_rows/0.0-255.json";
    let row = |value: &str| format!(r#"{{"0.3": {{"id": 3, "values": {{"0.99999": {value}}}}}}}"#);
    // A property the registry lacks: any form of a row, also a number that is not finite.
    for value in [r#"{"text": "x"}"#, r#"{"int": 5}"#, r#"{"group": "power", "quantity": "NaN"}"#] {
        assert_eq!(matched(&[], name, &row(value)), vec![], "{value}");
    }
    let found = matched(&[], name, &row(r#"{"txt": "x"}"#));
    assert!(found.iter().any(|f| f.message.contains("\"txt\"")), "{found:?}");
}

#[test]
fn a_file_of_many_wrong_values_names_the_first_and_how_many_more() {
    let list: Vec<usize> = (0..150).collect();
    let found = matched(&[], "data/cables/order.json", &serde_json::to_string(&list).unwrap());
    assert_eq!(found.len(), MOST + 1);
    assert!(found.iter().any(|f| f.message.ends_with(": 50")), "{found:?}");
}

#[test]
fn the_literal_start_of_a_pattern_is_that_of_every_match() {
    for (pattern, start) in [("^0\\.346\\[[0-9]+\\]$", "0.346["), ("^[0-9]+$", ""), ("^ab?c", "a"), ("^ab|c", ""), ("ab", ""), ("^a\\d", "a")] {
        assert_eq!(literal_start(pattern), start, "{pattern}");
    }
    assert!(matches("^0\\.346\\[[0-9]+\\]$", "0.346[12]") && !matches("^0\\.346\\[[0-9]+\\]$", "0.3461[12]"));
}

#[test]
fn the_matcher_knows_every_keyword_of_the_schemas() {
    fn keywords(schema: &Value, out: &mut BTreeSet<String>) {
        for (key, value) in schema.as_object().into_iter().flatten() {
            out.insert(key.clone());
            match key.as_str() {
                "properties" | "patternProperties" | "$defs" => value.as_object().unwrap().values().for_each(|s| keywords(s, out)),
                "items" | "additionalProperties" | "propertyNames" => keywords(value, out),
                "anyOf" => value.as_array().unwrap().iter().for_each(|s| keywords(s, out)),
                _ => {}
            }
        }
    }
    let demo = split(&demo_project()).unwrap();
    let schemas = crate::storage::schema::values(demo.iter().map(|(n, c)| (n.as_str(), c.as_slice())), &demo_project()).unwrap();
    let mut used = BTreeSet::new();
    schemas.values().for_each(|schema| keywords(schema, &mut used));
    // Annotations, then what `Match` matches: a new keyword is added there first.
    let known = [
        "$schema", "$defs", "title", "description", "deprecated",
        "$ref", "additionalProperties", "anyOf", "const", "enum", "items", "minProperties", "minimum", "pattern", "patternProperties", "properties", "propertyNames", "required", "type",
    ];
    let unknown: Vec<&String> = used.iter().filter(|key| !known.contains(&key.as_str())).collect();
    assert!(unknown.is_empty(), "{unknown:?}");
}
