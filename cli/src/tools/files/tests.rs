use super::*;
use crate::testing::{run, session, temp_dir};

/// The demo project with its first schematic pages in `=PLANT+CAB1`, written as a project
/// folder; returns the folder.
fn demo_folder(name: &str) -> PathBuf {
    demo_as(name, "demo.oecproj")
}

/// The same project written as `file` (a project folder or a split project) in a folder.
fn demo_as(name: &str, file: &str) -> PathBuf {
    demo_into(temp_dir(name), file)
}

/// The same project written as `file` into the empty folder `dir`.
fn demo_into(dir: PathBuf, file: &str) -> PathBuf {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    for page in ["2", "3"] {
        run(&mut s, "set_page", json!({ "page": page, "function": "PLANT", "location": "CAB1" })).unwrap();
    }
    run(&mut s, "save_project", json!({ "path": dir.join(file).to_str().unwrap() })).unwrap();
    dir
}

/// The group file of the row of the device `tag`, keyed by its id (layout 10).
fn device_file(dir: &Path, tag: &str) -> PathBuf {
    let on = OnDisk::named(dir).unwrap();
    let id = on.open().unwrap().names.get(tag).copied().unwrap();
    on.files().into_iter().find(|f| on.name_of(f).starts_with("data/devices/") && std::fs::read_to_string(f).unwrap().contains(&format!("\"{}\"", openecraft_core::storage::id_key(id)))).unwrap()
}

fn text(v: Value) -> String {
    v.as_str().unwrap().to_string()
}

#[test]
fn fmt_makes_hand_edited_files_canonical_and_is_idempotent() {
    let dir = demo_folder("files-fmt");
    let mut s = session();
    let path = dir.to_str().unwrap();
    let out = run(&mut s, "fmt", json!({ "path": path, "check": true })).unwrap();
    assert!(out["files"].as_u64().unwrap() > 10, "{out}");

    // Edited by hand: keys in another order, all on one line, a value at its default written.
    let (page, device) = (dir.join("pages").join("3.json"), device_file(&dir, "=PLANT+CAB1-K1"));
    let originals = [std::fs::read(&page).unwrap(), std::fs::read(&device).unwrap()];
    let mut edited: Value = serde_json::from_slice(&originals[0]).unwrap();
    edited["locked"] = json!(false);
    std::fs::write(&page, serde_json::to_vec(&edited).unwrap()).unwrap();
    let edited: Value = serde_json::from_slice(&originals[1]).unwrap();
    std::fs::write(&device, serde_json::to_vec(&edited).unwrap()).unwrap();

    let err = run(&mut s, "fmt", json!({ "path": path, "check": true })).unwrap_err();
    assert!(err.contains("(2)") && err.contains("pages/3.json") && err.contains("data/devices/"), "{err}");
    assert_ne!(std::fs::read(&page).unwrap(), originals[0], "--check writes nothing");

    let out = run(&mut s, "fmt", json!({ "path": path })).unwrap();
    assert_eq!(out["changed"].as_array().unwrap().len(), 2, "{out}");
    assert_eq!([std::fs::read(&page).unwrap(), std::fs::read(&device).unwrap()], originals);
    let again = run(&mut s, "fmt", json!({ "path": path })).unwrap();
    assert_eq!(again["changed"], json!([]));

    // Another program writes the folder: the files are read once it has.
    let held = fold::turn(&fsys::Native, &dir).unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(300));
            std::fs::write(&page, serde_json::to_vec(&serde_json::from_slice::<Value>(&originals[0]).unwrap()).unwrap()).unwrap();
            drop(held);
        });
        let out = run(&mut s, "fmt", json!({ "path": path })).unwrap();
        assert_eq!(out["changed"], json!(["pages/3.json"]));
    });

    // One file given by itself.
    std::fs::write(&page, serde_json::to_vec(&serde_json::from_slice::<Value>(&originals[0]).unwrap()).unwrap()).unwrap();
    let out = run(&mut s, "fmt", json!({ "files": page.to_str().unwrap() })).unwrap();
    assert_eq!(out["changed"], json!(["pages/3.json"]));
    assert_eq!(std::fs::read(&page).unwrap(), originals[0]);
    run(&mut s, "open_project", json!({ "path": dir.join("demo.oecproj").to_str().unwrap() })).unwrap();
}

#[test]
fn show_file_names_every_id_of_a_page_file() {
    let dir = demo_folder("files-show");
    let mut s = session();
    let file = dir.join("pages").join("3.json");
    let shown = text(run(&mut s, "show_file", json!({ "path": file.to_str().unwrap() })).unwrap());
    let original = std::fs::read_to_string(&file).unwrap();
    assert_eq!(shown.lines().count(), original.lines().count());
    let mut named = 0;
    for (line, out) in original.lines().zip(shown.lines()) {
        assert!(out.starts_with(line), "{out}");
        if line.trim_start().starts_with("\"id\":") {
            assert!(out.contains("  // "), "{out}");
            named += 1;
        }
    }
    assert!(named > 10, "{shown}");
    assert!(shown.contains("\"id\": 3,  // page 2"), "{shown}");
    assert!(shown.contains("// =PLANT\n"), "{shown}");
    assert!(shown.contains("// =PLANT+CAB1-Q1 on page 2"), "{shown}");
    assert!(run(&mut s, "show_file", json!({ "path": temp_dir("files-show-none").join("a.json").to_str().unwrap() })).is_err());
}

#[test]
fn find_device_finds_a_full_tag_and_a_plain_tag() {
    let dir = demo_folder("files-find");
    let mut s = session();
    let path = dir.to_str().unwrap();
    let full = run(&mut s, "find_device", json!({ "path": path, "tag": "=PLANT+CAB1-K1" })).unwrap();
    let devices = full["devices"].as_array().unwrap();
    assert_eq!(devices.len(), 1, "{full}");
    assert_eq!(devices[0]["tag"], "=PLANT+CAB1-K1");
    let places = devices[0]["places"].as_array().unwrap();
    let record = places.iter().find(|p| p["file"].as_str().unwrap().starts_with("data/devices/")).unwrap_or_else(|| panic!("{full}"));
    assert!(record["line"].as_u64().unwrap() >= 1);
    assert!(record["record"].as_str().unwrap().contains("GEN.CT-9A-24DC"), "{record}");
    assert!(places.iter().any(|p| p["file"].as_str().unwrap().starts_with("pages/")), "{full}");

    let plain = run(&mut s, "find_device", json!({ "path": dir.join("demo.oecproj").to_str().unwrap(), "tag": "-K1" })).unwrap();
    assert_eq!(plain, full);
    let err = run(&mut s, "find_device", json!({ "path": path, "tag": "-K99" })).unwrap_err();
    assert!(err.contains("-K99"), "{err}");

    // A split project: the same records.
    let split = demo_as("files-find-split", "demo.oecp");
    let found = run(&mut s, "find_device", json!({ "path": split.to_str().unwrap(), "tag": "-K1" })).unwrap();
    assert_eq!(found["devices"][0]["places"].as_array().unwrap().len(), places.len(), "{found}");
}

/// `path` relative to the folder the tests run in; none when it is on another drive (Windows).
fn relative(path: &Path) -> Option<PathBuf> {
    let cwd = std::env::current_dir().unwrap();
    if cwd.components().next() != path.components().next() {
        return None;
    }
    let common = cwd.components().zip(path.components()).take_while(|(a, b)| a == b).count();
    let mut rel: PathBuf = cwd.components().skip(common).map(|_| "..").collect();
    rel.extend(path.components().skip(common));
    Some(rel)
}

/// The file on one line with `locked` written at its default: not canonical. Returns the file
/// as it was.
fn edit(file: &Path) -> Vec<u8> {
    let original = std::fs::read(file).unwrap();
    let mut value: Value = serde_json::from_slice(&original).unwrap();
    value["locked"] = json!(false);
    std::fs::write(file, serde_json::to_vec(&value).unwrap()).unwrap();
    original
}

#[test]
fn fmt_names_and_types_files_given_by_a_relative_path() {
    let mut dir = demo_folder("files-relative");
    if relative(&dir).is_none() {
        // The temporary folder is on another drive than the tests: the project goes beside the test program.
        let near = std::env::current_exe().unwrap().with_file_name(format!("openecraft-cli-{}-files-relative", std::process::id()));
        let _ = std::fs::remove_dir_all(&near);
        std::fs::create_dir_all(&near).unwrap();
        dir = demo_into(near, "demo.oecproj");
    }
    let base = relative(&dir).expect("the test program is on the drive the tests run in");
    let mut s = session();
    let page = dir.join("pages").join("3.json");
    let original = edit(&page);
    let rel = base.join("pages").join("..").join("pages").join("3.json");
    assert!(rel.is_relative(), "{}", rel.display());
    let out = run(&mut s, "fmt", json!({ "files": rel.to_str().unwrap() })).unwrap();
    assert_eq!(out["changed"], json!(["pages/3.json"]), "{out}");
    assert_eq!(std::fs::read(&page).unwrap(), original);
    let out = run(&mut s, "fmt", json!({ "path": base.to_str().unwrap(), "check": true })).unwrap();
    assert!(out["files"].as_u64().unwrap() > 10, "{out}");
}

#[test]
fn fmt_refuses_a_project_of_a_newer_or_an_older_version() {
    let mut s = session();
    for (name, file) in [("files-version-folder", "demo.oecproj"), ("files-version-split", "demo.oecp")] {
        let dir = demo_as(name, file);
        let on = OnDisk::named(&dir).unwrap();
        let index = dir.join(&on.index);
        let original = std::fs::read(&index).unwrap();
        let page = dir.join("pages").join("3.json");
        let page_original = edit(&page);
        let edited = std::fs::read(&page).unwrap();
        let layout = |value: u32| {
            let mut v: Value = serde_json::from_slice(&original).unwrap();
            v["layout"] = value.into();
            std::fs::write(&index, serde_json::to_vec(&v).unwrap()).unwrap();
        };
        layout(storage::LAYOUT + 1);
        for args in [json!({ "path": dir.to_str().unwrap() }), json!({ "files": page.to_str().unwrap() }), json!({ "path": dir.to_str().unwrap(), "check": true })] {
            let err = run(&mut s, "fmt", args).unwrap_err();
            assert!(err.contains("newer version"), "{err}");
        }
        layout(storage::LAYOUT - 1);
        let err = run(&mut s, "fmt", json!({ "path": dir.to_str().unwrap() })).unwrap_err();
        assert!(err.contains("older version") && err.contains("save it once"), "{err}");
        assert_eq!(std::fs::read(&page).unwrap(), edited, "nothing written");
        std::fs::write(&index, &original).unwrap();
        run(&mut s, "fmt", json!({ "path": dir.to_str().unwrap() })).unwrap();
        assert_eq!(std::fs::read(&page).unwrap(), page_original);
    }
}

#[test]
fn fmt_and_show_file_take_only_files_of_a_project() {
    let dir = demo_folder("files-outside");
    let mut s = session();
    let loose = temp_dir("files-outside-loose").join("a.json");
    let content = "{\"b\":1,\"a\":2}";
    std::fs::write(&loose, content).unwrap();
    // Beside the project files, and the same file reached from above the project folder.
    let beside = dir.join("notes.json");
    std::fs::write(&beside, content).unwrap();
    let escaped = dir.join("pages").join("..").join("..").join(dir.file_name().unwrap()).join("notes.json");
    for file in [&loose, &beside, &escaped] {
        let err = run(&mut s, "fmt", json!({ "files": file.to_str().unwrap() })).unwrap_err();
        assert!(err.contains("is no file of a project"), "{err}");
        let err = run(&mut s, "show_file", json!({ "path": file.to_str().unwrap() })).unwrap_err();
        assert!(err.contains("is no file of a project"), "{err}");
    }
    assert_eq!(std::fs::read_to_string(&loose).unwrap(), content);
    assert_eq!(std::fs::read_to_string(&beside).unwrap(), content);
}

#[test]
fn fmt_covers_the_library_files_of_a_project_folder() {
    let dir = demo_folder("files-library");
    let mut s = session();
    let on = OnDisk::named(&dir).unwrap();
    let library = on.files().into_iter().find(|f| on.name_of(f).starts_with("library/") && !on.name_of(f).ends_with(".order.json")).expect("a library file");
    let original = std::fs::read(&library).unwrap();
    // On one line, the keys in their order.
    let line: String = String::from_utf8(original.clone()).unwrap().lines().map(str::trim).collect();
    std::fs::write(&library, line).unwrap();
    let err = run(&mut s, "fmt", json!({ "path": dir.to_str().unwrap(), "check": true })).unwrap_err();
    assert!(err.contains(&on.name_of(&library)), "{err}");
    run(&mut s, "fmt", json!({ "path": dir.to_str().unwrap() })).unwrap();
    assert_eq!(std::fs::read(&library).unwrap(), original);
}

#[test]
fn fmt_reports_a_file_that_does_not_read_as_its_type() {
    let dir = demo_folder("files-untyped");
    let mut s = session();
    let page = dir.join("pages").join("3.json");
    let mut value: Value = serde_json::from_slice(&std::fs::read(&page).unwrap()).unwrap();
    value["locked"] = json!("no");
    let edited = serde_json::to_vec(&value).unwrap();
    std::fs::write(&page, &edited).unwrap();
    let path = dir.to_str().unwrap();
    let err = run(&mut s, "fmt", json!({ "path": path, "check": true })).unwrap_err();
    assert!(err.contains("do not read as their type") && err.contains("pages/3.json"), "{err}");
    let out = run(&mut s, "fmt", json!({ "path": path })).unwrap();
    assert_eq!(out["not_typed"], json!(["pages/3.json"]), "{out}");
    assert_eq!(std::fs::read(&page).unwrap(), edited, "left as it is");
}

#[test]
fn reading_tools_leave_the_saves_of_an_open_project_folder() {
    let dir = demo_folder("files-seen");
    let mut s = session();
    let manifest = resolve(&dir.join("demo.oecproj"));
    run(&mut s, "open_project", json!({ "path": manifest.to_str().unwrap() })).unwrap();
    // Changed by hand (or by a pull) while the project is open.
    let page = dir.join("pages").join("3.json");
    let mut value: Value = serde_json::from_slice(&std::fs::read(&page).unwrap()).unwrap();
    value["description"] = json!("By hand");
    std::fs::write(&page, serde_json::to_vec(&value).unwrap()).unwrap();
    let mut other = session();
    run(&mut other, "show_file", json!({ "path": page.to_str().unwrap() })).unwrap();
    run(&mut other, "find_device", json!({ "path": dir.to_str().unwrap(), "tag": "-K1" })).unwrap();
    // A change of the session to the same page does not write over the hand edit.
    let _ = run(&mut s, "set_page", json!({ "page": "2", "scale": 50 }));
    assert!(std::fs::read_to_string(&page).unwrap().contains("By hand"));
}

#[test]
fn show_file_opens_no_project_above_the_mcp_root() {
    let dir = demo_as("files-root", "demo.oecp");
    let mut s = session();
    let page = dir.join("pages").join("3.json");
    assert!(run(&mut s, "show_file", json!({ "path": page.to_str().unwrap() })).is_ok());
    s.mcp_root = Some(dir.join("pages"));
    let err = run(&mut s, "show_file", json!({ "path": page.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("is no file of a project"), "{err}");
    s.mcp_root = Some(dir.clone());
    assert!(run(&mut s, "show_file", json!({ "path": page.to_str().unwrap() })).is_ok());
}

#[test]
fn ids_are_whole_numbers_after_keys_of_ids() {
    assert_eq!(ids_of("    \"id\": 12,"), [12]);
    assert_eq!(ids_of("{\"device\":12.0,\"pages\":[3, 4]}"), [12, 3, 4]);
    assert_eq!(ids_of("\"device\" : 12"), [12]);
    // Lengths and indexes of a copper bar are no ids.
    assert!(ids_of("      \"segments\": [120, 80],").is_empty());
    assert!(ids_of("      \"segment\": 1,").is_empty());
    assert!(ids_of("\"id\": 1.5").is_empty());
}

#[test]
fn find_device_refuses_a_blank_tag() {
    let dir = demo_folder("files-blank");
    let mut s = session();
    for tag in ["", "  "] {
        let err = run(&mut s, "find_device", json!({ "path": dir.to_str().unwrap(), "tag": tag })).unwrap_err();
        assert!(err.contains("Give a device tag"), "{err}");
    }
}

#[test]
fn find_device_finds_records_written_without_spaces() {
    let dir = demo_folder("files-spelling");
    let mut s = session();
    let device = device_file(&dir, "=PLANT+CAB1-K1");
    // Written by a script: one line, no spaces.
    let value: Value = serde_json::from_slice(&std::fs::read(&device).unwrap()).unwrap();
    std::fs::write(&device, serde_json::to_vec(&value).unwrap()).unwrap();
    let found = run(&mut s, "find_device", json!({ "path": dir.to_str().unwrap(), "tag": "-K1" })).unwrap();
    let places = found["devices"][0]["places"].as_array().unwrap();
    assert!(places.iter().any(|p| p["file"].as_str().unwrap().starts_with("data/devices/")), "{found}");
}

#[test]
fn find_device_finds_a_tag_kept_with_spaces() {
    let dir = temp_dir("files-spaces");
    let mut s = session();
    let mut prj = openecraft_core::sample::demo_project();
    let symbol = prj.pages.iter_mut().flat_map(|pg| pg.symbols.iter_mut()).find(|sym| sym.tag == "-K1").unwrap();
    symbol.tag = "-K1 ".into();
    s.replace(prj, None);
    run(&mut s, "save_project", json!({ "path": dir.join("demo.oecproj").to_str().unwrap() })).unwrap();
    let found = run(&mut s, "find_device", json!({ "path": dir.to_str().unwrap(), "tag": "-K1" })).unwrap();
    assert!(found["devices"].as_array().unwrap().iter().any(|d| d["tag"].as_str().unwrap().ends_with("-K1 ")), "{found}");
}

#[test]
fn find_device_finds_a_tag_kept_verbatim_by_its_name() {
    let dir = temp_dir("files-verbatim");
    let mut s = session();
    let mut prj = openecraft_core::sample::demo_project();
    let symbol = prj.pages.iter_mut().flat_map(|pg| pg.symbols.iter_mut()).find(|sym| sym.tag == "-K1").unwrap();
    // An aspect twice: no row builds it, the row keeps the whole tag and no name.
    symbol.tag = "=A1=B2-K1".into();
    s.replace(prj, None);
    run(&mut s, "save_project", json!({ "path": dir.join("demo.oecproj").to_str().unwrap() })).unwrap();
    let path = dir.to_str().unwrap();
    let found = run(&mut s, "find_device", json!({ "path": path, "tag": "-K1" })).unwrap();
    assert!(found["devices"].as_array().unwrap().iter().any(|d| d["tag"] == "=A1=B2-K1"), "{found}");
    let full = run(&mut s, "find_device", json!({ "path": path, "tag": "=A1=B2-K1" })).unwrap();
    assert_eq!(full["devices"].as_array().unwrap().len(), 1, "{full}");
}

#[test]
fn fmt_takes_a_file_given_twice_once() {
    let dir = demo_folder("files-twice");
    let mut s = session();
    let page = dir.join("pages").join("3.json");
    let original = edit(&page);
    let (path, files) = (dir.to_str().unwrap(), format!("{0}; {0}", page.to_str().unwrap()));
    let err = run(&mut s, "fmt", json!({ "path": path, "files": files, "check": true })).unwrap_err();
    assert!(err.contains("(1): pages/3.json") && !err.contains("pages/3.json, pages/3.json"), "{err}");
    let out = run(&mut s, "fmt", json!({ "path": path, "files": files })).unwrap();
    assert_eq!(out["changed"], json!(["pages/3.json"]), "{out}");
    assert_eq!(std::fs::read(&page).unwrap(), original);
}

/// The findings of an error of `check_files`: the JSON of its last line.
fn findings(err: &str) -> Vec<Value> {
    let last: Value = serde_json::from_str(err.lines().last().unwrap()).unwrap_or_else(|e| panic!("{e}: {err}"));
    last["findings"].as_array().unwrap().clone()
}

/// `text` with both sides of a merge conflict of git, as a merge leaves it.
fn conflicted(text: &[u8]) -> Vec<u8> {
    [b"<<<<<<< ours\n".as_slice(), text, b"=======\n", text, b">>>>>>> theirs\n"].concat()
}

#[test]
fn check_files_names_missing_pages_and_files_that_do_not_parse_with_their_lines() {
    let mut s = session();
    for (name, file) in [("files-check-folder", "demo.oecproj"), ("files-check-split", "demo.oecp")] {
        let dir = demo_as(name, file);
        let path = dir.to_str().unwrap();
        let out = run(&mut s, "check_files", json!({ "path": path })).unwrap();
        assert_eq!(out["findings"], json!([]), "{out}");
        assert!(out["files"].as_u64().unwrap() > 10, "{out}");

        // A page the index names without its file, and a page file that does not parse.
        let on = OnDisk::named(&dir).unwrap();
        let index = dir.join(&on.index);
        let original = std::fs::read(&index).unwrap();
        let mut v: Value = serde_json::from_slice(&original).unwrap();
        v["pages"].as_array_mut().unwrap().push(json!("9301"));
        std::fs::write(&index, storage::canonical(&v).unwrap()).unwrap();
        let line = String::from_utf8(std::fs::read(&index).unwrap()).unwrap().lines().position(|l| l.contains("9301")).unwrap() + 1;
        let err = run(&mut s, "check_files", json!({ "path": path })).unwrap_err();
        assert!(err.contains(&format!("{}:{line}: ", on.index)) && err.contains("pages/9301.json") && err.contains("(missing_object)"), "{err}");

        let page = dir.join("pages").join("3.json");
        let page_original = std::fs::read(&page).unwrap();
        std::fs::write(&page, b"{\n  \"id\": 3,\n  \"name\"\n}\n").unwrap();
        let err = run(&mut s, "check_files", json!({ "path": path })).unwrap_err();
        assert!(err.contains("(2)") && err.contains("pages/3.json:4: ") && err.contains("(parse)"), "{err}");
        // The findings again as JSON on the last line.
        let found = findings(&err);
        assert_eq!(found.len(), 2, "{err}");
        assert!(found.iter().any(|f| f["file"] == json!(on.index) && f["line"] == json!(line) && f["problem"] == "missing_object"), "{err}");
        assert!(found.iter().any(|f| f["file"] == "pages/3.json" && f["line"] == 4 && f["problem"] == "parse" && f["message"].is_string()), "{err}");

        // Repaired, the files pass again.
        std::fs::write(&page, page_original).unwrap();
        std::fs::write(&index, &original).unwrap();
        run(&mut s, "check_files", json!({ "path": path })).unwrap();
    }
}

#[test]
fn check_files_names_a_merge_conflict_in_the_index_and_the_manifest_with_its_line() {
    let mut s = session();
    for (name, file) in [("files-check-conflict-folder", "demo.oecproj"), ("files-check-conflict-split", "demo.oecp")] {
        let dir = demo_as(name, file);
        let path = dir.to_str().unwrap();
        let on = OnDisk::named(&dir).unwrap();
        let index = dir.join(&on.index);
        let original = std::fs::read(&index).unwrap();
        // Before the version check, which reads the index; a page that does not parse is named too.
        std::fs::write(&index, conflicted(&original)).unwrap();
        let page = dir.join("pages").join("3.json");
        let page_original = std::fs::read(&page).unwrap();
        std::fs::write(&page, b"{\n  \"id\": 3,\n").unwrap();
        let err = run(&mut s, "check_files", json!({ "path": path })).unwrap_err();
        assert!(err.contains(&format!("{}:1: ", on.index)) && err.contains("(parse)"), "{err}");
        let found = findings(&err);
        let files: BTreeSet<&str> = found.iter().map(|f| f["file"].as_str().unwrap()).collect();
        assert_eq!(files, BTreeSet::from([on.index.as_str(), "pages/3.json"]), "{err}");
        assert_eq!(found.len(), 2, "{err}");
        assert!(found.iter().all(|f| f["problem"] == "parse"), "{err}");
        std::fs::write(&index, &original).unwrap();
        std::fs::write(&page, page_original).unwrap();
        run(&mut s, "check_files", json!({ "path": path })).unwrap();
    }
    // The manifest of a project folder.
    let dir = demo_as("files-check-conflict-manifest", "demo.oecproj");
    let manifest = dir.join("demo.oecproj");
    let original = std::fs::read(&manifest).unwrap();
    std::fs::write(&manifest, conflicted(&original)).unwrap();
    let err = run(&mut s, "check_files", json!({ "path": dir.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("demo.oecproj:1: ") && err.contains("(parse)"), "{err}");
    assert_eq!(findings(&err).len(), 1, "{err}");
}

#[test]
fn check_files_names_ids_used_twice_and_records_in_the_wrong_file() {
    let mut s = session();
    let dir = demo_as("files-check-twice", "demo.oecproj");
    let path = dir.to_str().unwrap();
    // A page file copied by hand under another name: its IDs are used twice, and the page
    // is in the file of another one.
    let page = std::fs::read(dir.join("pages").join("3.json")).unwrap();
    std::fs::write(dir.join("pages").join("9401.json"), &page).unwrap();
    let index = dir.join("project.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    v["pages"].as_array_mut().unwrap().push(json!("9401"));
    std::fs::write(&index, storage::canonical(&v).unwrap()).unwrap();
    let err = run(&mut s, "check_files", json!({ "path": path })).unwrap_err();
    let found = findings(&err);
    let of = |problem: &str| found.iter().filter(|f| f["problem"] == problem).map(|f| f["file"].as_str().unwrap().to_string()).collect::<BTreeSet<_>>();
    assert!(of("duplicate_id").contains("pages/9401.json") && of("duplicate_id").contains("pages/3.json"), "{err}");
    assert!(of("wrong_file").contains("pages/9401.json"), "{err}");
    assert!(found.iter().all(|f| f["file"] != storage::INDEX), "the index of a folder is named project.json: {err}");
}

#[test]
fn check_files_refuses_a_project_of_an_older_version() {
    let dir = demo_as("files-check-older", "demo.oecp");
    let index = dir.join("demo.oecp");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    v["layout"] = (storage::LAYOUT - 1).into();
    std::fs::write(&index, serde_json::to_vec(&v).unwrap()).unwrap();
    let err = run(&mut session(), "check_files", json!({ "path": dir.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("older version") && err.contains("check its files"), "{err}");
    // A project folder whose manifest names an older layout.
    let dir = demo_as("files-check-older-folder", "demo.oecproj");
    let manifest = dir.join("demo.oecproj");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    v["layout"] = (v["layout"].as_u64().unwrap() - 1).into();
    std::fs::write(&manifest, serde_json::to_vec(&v).unwrap()).unwrap();
    let err = run(&mut session(), "check_files", json!({ "path": dir.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("older version") && err.contains("check its files"), "{err}");
}

#[test]
fn check_files_names_a_file_that_does_not_parse_in_a_project_of_an_older_version() {
    let dir = demo_as("files-check-older-parse", "demo.oecp");
    let index = dir.join("demo.oecp");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    v["layout"] = (storage::LAYOUT - 1).into();
    std::fs::write(&index, serde_json::to_vec(&v).unwrap()).unwrap();
    std::fs::write(dir.join("pages").join("3.json"), b"{\n  \"id\": 3,\n").unwrap();
    let err = run(&mut session(), "check_files", json!({ "path": dir.to_str().unwrap() })).unwrap_err();
    let found = findings(&err);
    assert_eq!(found.len(), 1, "{err}");
    assert!(found[0]["file"] == "pages/3.json" && found[0]["problem"] == "parse", "{err}");
}

#[test]
fn check_files_reads_the_hidden_files_the_reader_of_the_project_reads() {
    let mut s = session();
    for (name, file) in [("files-check-hidden-folder", "demo.oecproj"), ("files-check-hidden-split", "demo.oecp")] {
        let dir = demo_as(name, file);
        let path = dir.to_str().unwrap();
        // The reader joins every file of the folder of the devices, a hidden one too.
        std::fs::write(dir.join("data").join("devices").join(".hidden.json"), b"{ \"a\": ").unwrap();
        assert!(OnDisk::named(&dir).unwrap().open().is_err(), "{name}");
        let err = run(&mut s, "check_files", json!({ "path": path })).unwrap_err();
        assert!(findings(&err).iter().any(|f| f["file"] == "data/devices/.hidden.json" && f["problem"] == "parse"), "{err}");
    }
}

#[test]
fn check_files_leaves_a_stopped_save_of_a_split_project_as_it_is_and_names_it() {
    let dir = demo_as("files-check-journal", "demo.oecp");
    let journal = dir.join(".oecp-save");
    let content = br#"{"index": "demo.oecp", "new": false, "write": [], "remove": ["pages/3.json"]}"#;
    std::fs::write(&journal, content).unwrap();
    let page = std::fs::read(dir.join("pages").join("3.json")).unwrap();
    let err = run(&mut session(), "check_files", json!({ "path": dir.to_str().unwrap() })).unwrap_err();
    assert!(findings(&err).iter().any(|f| f["file"] == ".oecp-save" && f["line"] == 1 && f["problem"] == "parse"), "{err}");
    // Nothing written: the journal and the page it would remove are still there.
    assert_eq!(std::fs::read(&journal).unwrap(), content);
    assert_eq!(std::fs::read(dir.join("pages").join("3.json")).unwrap(), page);
}

#[test]
fn fold_journal_refuses_a_commit_while_changes_of_the_journal_wait() {
    use openecraft_core::engine::{journal::Line, ClientId, Origin, Txn};
    use openecraft_core::store::journal;
    let dir = demo_folder("fold-journal");
    let mut s = session();
    let path = dir.to_str().unwrap();
    assert_eq!(run(&mut s, "fold_journal", json!({ "path": path })).unwrap(), json!({ "folded": 0 }));
    // A program that ended before its fold left a line.
    let txn = Txn::new(ClientId(1), Origin::Editor, "rename_page", 0, Vec::new());
    std::fs::create_dir_all(dir.join(journal::DIR)).unwrap();
    std::fs::write(dir.join(journal::DIR).join("1-2026-12-03-dead.jsonl"), Line::at(5, 1, "dead", &txn, 0).to_json()).unwrap();
    let refused = run(&mut s, "fold_journal", json!({ "path": path })).unwrap_err();
    assert!(refused.contains("commit"), "{refused}");
    // The commit of a merge goes on: the editor writes the changes after it.
    if openecraft_git::installed() {
        for args in [&["init", "-q"][..], &["add", "-A"], &["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=no-hooks", "commit", "-q", "-m", "first"]] {
            openecraft_git::git(&dir, args, None).unwrap();
        }
        assert!(run(&mut s, "fold_journal", json!({ "path": path })).is_err());
        let head = dir.join(".git/MERGE_HEAD");
        std::fs::write(&head, openecraft_git::commit_of(&dir, "HEAD").unwrap() + "\n").unwrap();
        let out = run(&mut s, "fold_journal", json!({ "path": path })).unwrap();
        assert!(out["folded"] == 0 && out["waiting"].is_string(), "{out}");
        std::fs::remove_file(head).unwrap();
    }
    // A run that opens the folder replays it and writes it with its next change: the commit may go on.
    run(&mut s, "open_project", json!({ "path": dir.join("demo.oecproj").to_str().unwrap() })).unwrap();
    s.edit_typed("rename", |prj| {
        let mut next = prj.clone();
        next.info.name = "Renamed".into();
        Ok((next, ()))
    })
    .unwrap();
    s.commit();
    s.host_refused().unwrap();
    assert!(run(&mut s, "fold_journal", json!({ "path": path })).is_ok());
}

#[test]
fn file_schemas_of_a_project_has_its_own_properties_and_editor_settings() {
    let dir = temp_dir("files-schemas");
    let mut s = session();
    run(&mut s, "new_project", json!({})).unwrap();
    run(&mut s, "define_property", json!({ "key": "user.max_load", "name": "Max load", "class": "device", "type": "quantity", "unit_group": "power", "unit": "kW" })).unwrap();
    run(&mut s, "save_project", json!({ "path": dir.join("p.oecproj").to_str().unwrap() })).unwrap();
    let id = openecraft_core::schema::Schema::of(&OnDisk::named(&dir).unwrap().open().unwrap()).by_name("user.max_load").unwrap().id.to_string();

    let out = run(&mut s, "file_schemas", json!({ "project": dir.to_str().unwrap() })).unwrap();
    assert_eq!(out["settings"]["written"], true, "{out}");
    let rows: Value = serde_json::from_slice(&std::fs::read(dir.join(".cache/schemas/data.property_rows.schema.json")).unwrap()).unwrap();
    let load = &rows["$defs"]["values"]["properties"][&id];
    assert_eq!(load["title"], "user.max_load");
    assert_eq!(load["anyOf"][0]["properties"]["group"], json!({ "const": "power" }));
    assert!(load["description"].as_str().unwrap().contains("kW"), "{load}");
    let settings: Value = serde_json::from_slice(&std::fs::read(dir.join(".vscode/settings.json")).unwrap()).unwrap();
    assert!(settings["json.schemas"].as_array().unwrap().iter().any(|s| s["url"] == "./.cache/schemas/page.schema.json"));
    assert_eq!(std::fs::read(dir.join(".cache/.gitignore")).unwrap(), b"*\n");

    // Settings of the folder's own stay; the project's files still check.
    std::fs::write(dir.join(".vscode/settings.json"), "{}").unwrap();
    let out = run(&mut s, "file_schemas", json!({ "project": dir.to_str().unwrap() })).unwrap();
    assert_eq!(out["settings"]["written"], false);
    assert_eq!(std::fs::read_to_string(dir.join(".vscode/settings.json")).unwrap(), "{}");
    run(&mut s, "check_files", json!({ "path": dir.to_str().unwrap() })).unwrap();

    // The schemas of the skill: built-in definitions only.
    let plain = temp_dir("files-schemas-plain");
    run(&mut s, "file_schemas", json!({ "path": plain.to_str().unwrap() })).unwrap();
    let rows: Value = serde_json::from_slice(&std::fs::read(plain.join("data.property_rows.schema.json")).unwrap()).unwrap();
    assert!(rows["$defs"]["values"]["properties"].get(&id).is_none());
    assert!(run(&mut s, "file_schemas", json!({})).is_err());
}

/// Roadmap 3.17b: `repair_project` shows what it would do, and with `apply` takes a damaged page from the daily backup.
#[test]
fn repair_project_takes_a_damaged_page_from_the_backup() {
    let dir = demo_folder("files-repair");
    let (path, page) = (dir.to_str().unwrap(), dir.join("pages").join("3.json"));
    let mut s = session();
    assert!(run(&mut s, "repair_project", json!({ "path": path })).unwrap_err().contains("nothing to repair"));
    // The next save takes the backup.
    run(&mut s, "open_project", json!({ "path": dir.join("demo.oecproj").to_str().unwrap() })).unwrap();
    run(&mut s, "set_page", json!({ "page": "2", "function": "OTHER" })).unwrap();
    run(&mut s, "save_project", json!({})).unwrap();
    let good = std::fs::read(&page).unwrap();
    std::fs::write(&page, &good[..good.len() / 2]).unwrap();

    let mut s = session();
    let out = run(&mut s, "repair_project", json!({ "path": path })).unwrap();
    assert_eq!((&out["files"][0]["file"], &out["applied"]), (&json!("pages/3.json"), &json!(false)), "{out}");
    assert_ne!(std::fs::read(&page).unwrap(), good, "only shown");
    let out = run(&mut s, "repair_project", json!({ "path": path, "apply": true })).unwrap();
    assert_eq!(std::fs::read(&page).unwrap(), good, "{out}");
    let kept = PathBuf::from(out["kept"].as_str().unwrap());
    assert_eq!(std::fs::read(kept.join("pages").join("3.json")).unwrap(), good[..good.len() / 2]);
}

/// The backup is of an earlier hour: an agent takes from it only what comes back as last saved, a person the rest too.
#[test]
fn an_agent_repairs_no_earlier_state_of_a_project() {
    use openecraft_core::engine::Origin;
    use openecraft_core::model::checks::AgentPolicy;
    let dir = demo_folder("files-repair-agent");
    let (manifest, index, page) = (dir.join("demo.oecproj"), dir.join("project.json"), dir.join("pages").join("3.json"));
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": manifest })).unwrap();
    // The first save takes the backup, then a person changes the setting.
    run(&mut s, "set_page", json!({ "page": "2", "function": "OTHER" })).unwrap();
    run(&mut s, "save_project", json!({})).unwrap();
    s.origin = Origin::Editor;
    s.edit("", |p| p.check_settings.agents = AgentPolicy::None).unwrap();
    s.save(None).unwrap();
    let (good, saved) = (std::fs::read(&page).unwrap(), std::fs::read(&index).unwrap());
    let damaged = &saved[..saved.len() / 2];
    let call = |origin: Origin, apply: bool| {
        let mut s = session();
        s.origin = origin;
        run(&mut s, "repair_project", json!({ "path": dir, "apply": apply }))
    };
    // With the history of the day it comes back as last saved, and so does a page nobody changed.
    for (file, content) in [(&index, &saved), (&page, &good)] {
        std::fs::write(file, b"{").unwrap();
        assert_eq!(call(Origin::Mcp, true).unwrap()["files"][0]["as_saved"], json!(true));
        assert!(std::fs::read(file).unwrap() == *content);
    }
    // Without it the backup alone is left, whose setting is that of the morning.
    std::fs::write(&index, damaged).unwrap();
    std::fs::remove_dir_all(dir.join("history")).unwrap();
    assert_eq!(call(Origin::Mcp, false).unwrap()["files"][0]["as_saved"], json!(false));
    let e = call(Origin::Mcp, true).unwrap_err();
    assert_eq!(openecraft_api::kind_of(&e), openecraft_api::ErrorKind::Refused, "{e}");
    assert_eq!(std::fs::read(&index).unwrap(), damaged, "nothing is written");
    call(Origin::Cli, true).unwrap();
}

/// A repair of the project the session has open reads it again: the next change keeps what another program wrote.
#[test]
fn repair_project_of_the_open_project_reads_it_again() {
    let dir = demo_folder("files-repair-open");
    let (page, other) = (dir.join("pages").join("3.json"), dir.join("pages").join("2.json"));
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": dir.join("demo.oecproj").to_str().unwrap() })).unwrap();
    // The first save takes the backup.
    run(&mut s, "set_page", json!({ "page": "2", "function": "OTHER" })).unwrap();
    run(&mut s, "save_project", json!({})).unwrap();
    let mut outside: Value = serde_json::from_slice(&std::fs::read(&other).unwrap()).unwrap();
    outside["description"] = json!("Changed outside");
    std::fs::write(&other, serde_json::to_vec(&outside).unwrap()).unwrap();
    std::fs::write(&page, b"{").unwrap();

    run(&mut s, "repair_project", json!({ "path": dir.to_str().unwrap(), "apply": true })).unwrap();
    let name = outside["name"].as_str().unwrap();
    run(&mut s, "set_page", json!({ "page": name, "name": "77" })).unwrap();
    run(&mut s, "save_project", json!({})).unwrap();
    let kept: Value = serde_json::from_slice(&std::fs::read(&other).unwrap()).unwrap();
    assert_eq!((&kept["description"], &kept["name"]), (&json!("Changed outside"), &json!("77")), "{kept}");
}

#[test]
fn every_file_of_the_demo_and_the_examples_matches_the_schema_of_its_kind() {
    let kinds = schema::values(sample_files().unwrap().iter().map(|(name, content)| (name.as_str(), content.as_slice())), &Project::default()).unwrap();
    let projects = std::iter::once(sample::demo_project()).chain(sample::EXAMPLES.iter().map(|e| (e.build)()));
    for prj in projects {
        // The schemas without samples, as a project that opens is matched.
        let frames = schema::values([], &prj).unwrap();
        // As a split project and as a project folder, whose library items are files of their own.
        let split = storage::split(&prj).unwrap();
        let mut folder = split.clone();
        library::extract(&mut folder).unwrap();
        for files in [split, folder] {
            assert_eq!(file_check::schema_findings(&files, &kinds), vec![], "{}", prj.info.name);
            assert_eq!(file_check::schema_findings(&files, &frames), vec![], "{}", prj.info.name);
        }
    }
}

#[test]
fn check_files_names_a_value_the_schema_of_its_kind_does_not_allow() {
    let dir = demo_folder("files-check-schema");
    let path = dir.to_str().unwrap();
    let mut s = session();
    let page = dir.join("pages").join("3.json");
    let original = std::fs::read(&page).unwrap();
    let mut v: Value = serde_json::from_slice(&original).unwrap();
    v["name"] = json!(["not", "a", "name"]);
    std::fs::write(&page, storage::canonical(&v).unwrap()).unwrap();
    let line = String::from_utf8(std::fs::read(&page).unwrap()).unwrap().lines().position(|l| l.contains("\"name\"")).unwrap() + 1;
    let err = run(&mut s, "check_files", json!({ "path": path })).unwrap_err();
    assert!(findings(&err).iter().any(|f| f["file"] == "pages/3.json" && f["line"] == json!(line) && f["problem"] == "schema" && f["message"].as_str().unwrap().contains("\"/name\"")), "{err}");
    std::fs::write(&page, original).unwrap();
    run(&mut s, "check_files", json!({ "path": path })).unwrap();
}

#[test]
fn check_files_takes_every_form_the_reader_takes() {
    let dir = demo_folder("files-check-forms");
    let path = dir.to_str().unwrap();
    let mut s = session();
    let pages: Vec<PathBuf> = std::fs::read_dir(dir.join("pages")).unwrap().map(|e| e.unwrap().path()).filter(|p| !p.to_string_lossy().ends_with(".graphics.json")).collect();
    let parsed = |page: &PathBuf| serde_json::from_slice::<Value>(&std::fs::read(page).unwrap()).unwrap();
    let page = pages.iter().find(|page| parsed(page)["symbols"].as_array().is_some_and(|list| !list.is_empty())).unwrap();
    let mut v = parsed(page);
    // No sample holds `null` or a text there; the reader takes both.
    v["symbols"][0]["xref_place"] = Value::Null;
    v["symbols"][0]["level"] = json!("2");
    std::fs::write(page, storage::canonical(&v).unwrap()).unwrap();
    let out = run(&mut s, "check_files", json!({ "path": path })).unwrap();
    assert_eq!(out["findings"], json!([]), "{out}");
    // Nor is it named when another file keeps the project from opening.
    let other = pages.iter().find(|other| *other != page).unwrap();
    let mut broken = parsed(other);
    broken["name"] = json!(["not", "a", "name"]);
    std::fs::write(other, storage::canonical(&broken).unwrap()).unwrap();
    let err = run(&mut s, "check_files", json!({ "path": path })).unwrap_err();
    let named: BTreeSet<String> = findings(&err).iter().filter(|f| f["problem"] == "schema").map(|f| f["file"].as_str().unwrap().to_string()).collect();
    assert_eq!(named, BTreeSet::from([format!("pages/{}", other.file_name().unwrap().to_str().unwrap())]), "{err}");
}

#[test]
fn an_agent_confirms_a_warned_host_only_when_the_setting_lets_it() {
    use openecraft_core::store::share::peer::{host_key_confirmed, Device};
    assert!(!is_on(None) && !is_on(Some("")) && !is_on(Some("false")));
    assert!(is_on(Some("true")) && is_on(Some(" TRUE ")) && is_on(Some("1")));
    let key = Device::generate("ann", "PC-1").unwrap().public();
    let refused = confirm_host_by_agent(&key, false).unwrap_err();
    assert!(refused.contains("--confirm-host") && refused.contains("OPENECRAFT_AGENTS_CONFIRM_HOST"), "{refused}");
    assert!(!host_key_confirmed(&key), "a refusal confirms nothing");
    assert!(confirm_host_by_agent("123 456", true).is_err(), "a code confirms nobody");
    assert_eq!(confirm_host_by_agent(&key, true).unwrap()["confirmed"], true);
    assert!(host_key_confirmed(&key));
}

#[test]
fn an_agent_lets_a_computer_in_only_when_the_setting_lets_it() {
    let mut s = session();
    s.origin = openecraft_core::engine::Origin::Mcp;
    // The setting is off unless the user turned it on, as in the tests.
    let refused = run(&mut s, "share_approve", json!({ "code": "123 456" })).unwrap_err();
    assert!(refused.contains("OPENECRAFT_AGENTS_APPROVE_JOINS") && refused.contains("terminal"), "{refused}");
    // Keeping one out and reading the requests are free, and so is the user at a terminal: no such request here.
    assert_eq!(run(&mut s, "share_requests", json!({})).unwrap()["requests"], json!([]));
    let denied = run(&mut s, "share_deny", json!({ "code": "123 456" })).unwrap_err();
    s.origin = openecraft_core::engine::Origin::Cli;
    assert_eq!(run(&mut s, "share_approve", json!({ "code": "123 456" })).unwrap_err(), denied);
    assert!(!denied.contains("OPENECRAFT"), "{denied}");
}
