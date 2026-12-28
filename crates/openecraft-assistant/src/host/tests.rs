use super::*;
use openecraft_core::sample::demo_project;
use std::path::Path;

fn args(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

#[test]
fn the_offer_lists_core_tools_and_the_meta_tools() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let host = ProjectHost::new(&plugins, &mut prj);
    let listed = listed(&host, &Offer::core());
    let names: Vec<&str> = listed.iter().map(|t| t.name.as_str()).collect();
    assert!(names.contains(&"place_symbol") && names.contains(&"check") && names.contains(&"call_tool"));
    assert!(!names.contains(&"routing_rules"), "not a core tool");
    assert!(listed.len() < host.tools().len());
    let all = super::listed(&host, &Offer::new(vec!["*".into()]));
    assert_eq!(all.len(), host.tools().len(), "all tools need no meta tools");
    assert!(Offer::new(vec!["parts_*".into()]).offers("parts_get"));
    assert!(!Offer::new(vec!["parts_*".into()]).offers("check"));
}

#[test]
fn meta_tools_find_describe_and_name_their_target() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let host = ProjectHost::new(&plugins, &mut prj);
    let offer = Offer::core();
    let found = meta(&host, &offer, "find_tools", &args(json!({ "query": "routing rules" }))).unwrap().unwrap();
    assert!(found["tools"].as_array().unwrap().iter().any(|t| t["name"] == "routing_rules" && t["offered"] == false));
    let described = meta(&host, &offer, "describe_tool", &args(json!({ "name": "place_symbol" }))).unwrap().unwrap();
    assert_eq!(described["inputSchema"]["type"], "object");
    assert_eq!(described["annotations"]["readOnlyHint"], false);
    assert!(meta(&host, &offer, "describe_tool", &args(json!({ "name": "fly" }))).unwrap().is_err());
    assert!(meta(&host, &offer, "place_symbol", &Map::new()).is_none());
    let (tool, inner) = target("call_tool", &args(json!({ "name": "list_pages", "arguments": { "work_area": "x" } }))).unwrap();
    assert_eq!((tool.as_str(), inner["work_area"].as_str()), ("list_pages", Some("x")));
    assert!(target("call_tool", &args(json!({ "name": "list_pages", "arguments": [] }))).is_err());
    assert!(is_meta(&offer, "call_tool") && !is_meta(&Offer::new(vec!["*".into()]), "call_tool"));
}

#[test]
fn the_project_host_runs_commands_and_results() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let pages = prj.pages.len();
    let mut host = ProjectHost::new(&plugins, &mut prj);
    let listed = host.call("list_pages", &Map::new()).unwrap();
    assert_eq!(listed.as_array().map(Vec::len), Some(pages));
    assert!(!host.changed);
    assert!(host.call("check", &Map::new()).unwrap()["issues"].is_array());
    assert_eq!(host.effect("report", &args(json!({ "kind": "device_list" }))), Some(Effect::Read));
    assert_eq!(host.effect("place_symbol", &Map::new()), Some(Effect::Change));
    host.call("add_page", &Map::new()).unwrap();
    assert!(host.changed);
    assert!(host.call("fly", &Map::new()).is_err());
    assert!(host.call("export", &args(json!({ "format": "dxf", "path": "a.dxf" }))).is_err(), "the host writes no files");
    assert!(host.prompts().as_array().unwrap().len() >= 4);
    assert!(host.prompt("review_project", &Map::new()).unwrap().contains("check"));
    assert_eq!(prj.pages.len(), pages + 1);
}

#[test]
fn the_editor_host_tells_and_shows_what_the_user_looks_at() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let p = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let id = prj.pages[p].symbols[0].id;
    let tag = prj.pages[p].symbols[0].tag.clone();
    let other = (p + 1) % prj.pages.len();
    let second = openecraft_core::structure::page_full_name(&prj.pages[other]);
    let mut host = EditorHost::new(&plugins, &mut prj, p, vec![id, 999_999]);
    let names: Vec<String> = listed(&host, &editor_offer()).into_iter().map(|t| t.name).collect();
    assert!(names.contains(&"get_selection".to_string()) && names.contains(&"place_symbol".to_string()));
    assert!(!names.contains(&"open_project".to_string()), "the editor opens projects itself");
    let shown = host.call("get_selection", &Map::new()).unwrap();
    assert_eq!(shown["selected"][0]["tag"], json!(tag));
    assert_eq!(shown["selected"][1], json!({ "id": 999_999 }));
    assert_eq!(host.effect("show_items", &Map::new()), Some(Effect::Read));
    host.call("show_items", &args(json!({ "page": second, "ids": [] }))).unwrap();
    assert_eq!(host.show, Some((other, Vec::new())));
    assert!(host.call("show_items", &args(json!({ "page": "nope" }))).is_err());
    assert!(host.instructions().contains("get_selection"));
}

#[test]
fn a_project_of_its_own_keeps_nothing_of_a_failing_change() {
    let mut prj = demo_project();
    let before = prj.clone();
    let failed = Workspace::change(&mut prj, "add_page", &mut |p| {
        p.pages.clear();
        Err("refused".into())
    });
    assert_eq!(failed, Err("refused".to_string()));
    assert_eq!(prj, before);
}

/// A project in a folder of a memory file system, with the notes of the syncs it was given.
struct Folder {
    prj: Project,
    fs: Fs,
    dir: PathBuf,
    notes: Vec<Synced>,
}

impl Workspace for Folder {
    fn project(&self) -> &Project {
        &self.prj
    }

    fn read(&mut self, f: &mut dyn FnMut(&mut Project) -> Result<Value, String>) -> Result<Value, String> {
        f(&mut self.prj.clone())
    }

    fn run_command(&mut self, plugins: &Plugins, command: &Command, args: &Map<String, Value>) -> Result<Value, String> {
        plugins.run(command, &mut self.prj, args)
    }

    fn run_batch(&mut self, plugins: &Plugins, batch: &Batch) -> Result<Vec<Value>, String> {
        Workspace::run_batch(&mut self.prj, plugins, batch)
    }

    fn change(&mut self, name: &str, f: &mut dyn FnMut(&mut Project) -> Result<Value, String>) -> Result<Value, String> {
        self.prj.change(name, f)
    }

    fn folder(&self) -> Option<(Fs, PathBuf)> {
        Some((self.fs.clone(), self.dir.clone()))
    }

    fn note_sync(&mut self, notes: Vec<Synced>) {
        self.notes = notes;
    }
}

#[test]
fn the_editor_host_offers_the_library_tools_with_a_folder_and_answers_as_the_shared_functions() {
    use openecraft_core::model::symlib::UserSymbol;
    use openecraft_core::store::layout::ProjectFolderStore;
    use openecraft_core::store::{library_sync, ProjectStore};
    let plugins = Plugins::new(Vec::<String>::new());
    // Without a folder: not offered.
    let mut prj = demo_project();
    let host = EditorHost::new(&plugins, &mut prj, 0, Vec::new());
    let names: Vec<String> = listed(&host, &editor_offer()).into_iter().map(|t| t.name).collect();
    assert!(!names.contains(&"library_history".to_string()) && !names.contains(&"sync_library".to_string()));

    let memory = openecraft_core::fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let (plant, company) = (PathBuf::from("/mem/host/plant/Plant.oecproj"), PathBuf::from("/mem/host/company/Company.oecproj"));
    let mut base = demo_project();
    base.symbols.push(UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    ProjectFolderStore::create_in(&fs, &plant, &base).unwrap();
    let mut other = base.clone();
    other.symbols.push(UserSymbol { key: "user:new".into(), name: "New".into(), ..Default::default() });
    ProjectFolderStore::create_in(&fs, &company, &other).unwrap();
    let prj = ProjectFolderStore::open_in(&fs, &plant).unwrap().load().unwrap().project;
    let dir = plant.parent().unwrap().to_path_buf();
    let mut work = Folder { prj: prj.clone(), fs: fs.clone(), dir: dir.clone(), notes: Vec::new() };
    let mut host = EditorHost::new(&plugins, &mut work, 0, Vec::new());
    let names: Vec<String> = listed(&host, &editor_offer()).into_iter().map(|t| t.name).collect();
    assert!(names.contains(&"library_history".to_string()) && names.contains(&"sync_library".to_string()), "{names:?}");
    assert_eq!(host.effect("sync_library", &args(json!({ "source": "x" }))), Some(Effect::Change));
    assert_eq!(host.effect("sync_library", &args(json!({ "source": "x", "dry_run": true }))), Some(Effect::Read));

    // The answers are those of the shared functions the command line calls.
    let history = host.call("library_history", &args(json!({ "kind": "symbol" }))).unwrap();
    let expected = openecraft_core::store::history::answer(Some(&openecraft_core::store::history::library(&*fs, &dir)), &prj, Some("symbol"), None, None).unwrap();
    assert_eq!(history, expected);
    assert!(names.contains(&"project_history".to_string()));
    assert_eq!(host.effect("project_history", &args(json!({}))), Some(Effect::Read));
    let operations = host.call("project_history", &args(json!({ "limit": 5 }))).unwrap();
    let query = openecraft_core::store::journal_history::Query { limit: 5, ..Default::default() };
    assert_eq!(operations, openecraft_core::store::journal_history::query(&*fs, &dir, &query));
    assert!(names.contains(&"list_deletions".to_string()));
    assert_eq!(host.effect("list_deletions", &args(json!({}))), Some(Effect::Read));
    let deleted = host.call("list_deletions", &args(json!({ "other": serde_json::to_value(&prj).unwrap() }))).unwrap();
    assert_eq!(deleted["deleted"], json!([]), "{deleted}");
    let source = company.parent().unwrap().display().to_string();
    let dry = host.call("sync_library", &args(json!({ "source": source, "dry_run": true }))).unwrap();
    assert_eq!(dry, library_sync::sync(&*fs, &prj, Some(&dir), Path::new(&source), true, &[]).unwrap().answer);
    assert!(!host.project.changed);
    let done = host.call("sync_library", &args(json!({ "source": source }))).unwrap();
    assert_eq!(done["taken"], 1, "{done}");
    assert!(host.project.changed);
    assert!(work.prj.symbols.iter().any(|s| s.key == "user:new"));
    assert_eq!(work.notes.len(), 1, "the notes for the save are left before the take");
}

#[test]
fn an_agent_of_the_editor_sends_library_items_only_to_the_master_of_the_project() {
    use openecraft_core::model::symlib::UserSymbol;
    use openecraft_core::store::layout::ProjectFolderStore;
    use openecraft_core::store::ProjectStore;
    let plugins = Plugins::new(Vec::<String>::new());
    let fs: Fs = openecraft_core::fsys::MemoryFs::shared();
    let (plant, company) = (PathBuf::from("/mem/publish/plant/Plant.oecproj"), PathBuf::from("/mem/publish/company/Company.oecproj"));
    let mut prj = demo_project();
    ProjectFolderStore::create_in(&fs, &company, &prj).unwrap();
    prj.symbols.push(UserSymbol { key: "user:new".into(), name: "New".into(), ..Default::default() });
    let target = company.parent().unwrap().display().to_string();
    prj.standards.masters.insert("general".into(), target.clone());
    ProjectFolderStore::create_in(&fs, &plant, &prj).unwrap();
    let mut work = Folder { prj, fs: fs.clone(), dir: plant.parent().unwrap().to_path_buf(), notes: Vec::new() };
    let mut host = EditorHost::new(&plugins, &mut work, 0, Vec::new());
    assert!(editor_offer().offers("publish_library"));
    assert_eq!(host.effect("publish_library", &Map::new()), Some(Effect::Read), "a list unless told otherwise");
    assert_eq!(host.effect("publish_library", &args(json!({ "dry_run": false }))), Some(Effect::Change));
    let refused = host.call("publish_library", &args(json!({ "target": "/mem/elsewhere", "dry_run": false }))).unwrap_err();
    assert_eq!(openecraft_api::kind_of(&refused), openecraft_api::ErrorKind::Refused);
    let sent = host.call("publish_library", &args(json!({ "target": target, "items": "symbol:user:new", "dry_run": false }))).unwrap();
    assert_eq!(sent["sent"], 1, "{sent}");
    assert!(!host.project.changed, "the project stays as it is");
    let master = ProjectFolderStore::open_in(&fs, &company).unwrap().load().unwrap().project;
    assert!(master.symbols.iter().any(|s| s.key == "user:new"));
}

#[test]
fn the_editor_host_opens_pages_selects_and_previews() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let index = openecraft_core::index::Index::build(&prj);
    let (tag, main) = index.devices.iter().find_map(|(tag, d)| d.mains.first().map(|m| (tag.clone(), *m))).unwrap();
    let functions: Vec<u64> = prj.pages[main.page].symbols.iter().filter(|s| s.tag == tag).map(|s| s.id).collect();
    let name = openecraft_core::structure::page_full_name(&prj.pages[1]);
    let pages = prj.pages.len();
    let mut host = EditorHost::new(&plugins, &mut prj, 0, Vec::new());
    for tool in ["open_page", "set_selection", "preview"] {
        assert_eq!(host.effect(tool, &Map::new()), Some(Effect::Read), "{tool}");
        assert!(editor_offer().offers(tool), "{tool}");
    }
    host.call("open_page", &args(json!({ "page": name }))).unwrap();
    assert_eq!((host.page, host.show.clone()), (1, Some((1, Vec::new()))));
    host.call("open_page", &args(json!({ "position": pages }))).unwrap();
    assert_eq!(host.page, pages - 1);
    let past = host.call("open_page", &args(json!({ "position": 0 }))).unwrap_err();
    assert_eq!(openecraft_api::kind_of(&past), openecraft_api::ErrorKind::OutOfRange);
    assert!(host.call("open_page", &args(json!({ "page": name, "position": 1 }))).is_err(), "one of them");
    assert!(host.call("open_page", &Map::new()).is_err());
    let unknown = host.call("open_page", &args(json!({ "device": "-NOPE9" }))).unwrap_err();
    assert_eq!(openecraft_api::kind_of(&unknown), openecraft_api::ErrorKind::NotFound);
    let opened = host.call("open_page", &args(json!({ "device": tag }))).unwrap();
    assert_eq!(host.page, main.page, "the page of its main function");
    assert_eq!(opened["selected"], json!([]));
    let selected = host.call("set_selection", &args(json!({ "tag": tag }))).unwrap();
    assert_eq!(host.selection, functions);
    assert_eq!(host.show, Some((main.page, functions.clone())));
    assert_eq!(selected["selected"][0]["tag"], json!(tag));
    let missing = host.call("set_selection", &args(json!({ "ids": [999_999] }))).unwrap_err();
    assert_eq!(openecraft_api::kind_of(&missing), openecraft_api::ErrorKind::NotFound);
    assert!(host.call("set_selection", &args(json!({ "tag": tag, "ids": [] }))).is_err(), "ids or tag");
    // The preview of the open page draws its selection: centred on it.
    let centred = host.call("preview", &args(json!({ "centre_view": true }))).unwrap();
    assert!(centred.as_str().unwrap().starts_with("<svg") && !centred.as_str().unwrap().contains("viewBox=\"0 0 420 297\""));
    host.call("set_selection", &Map::new()).unwrap();
    assert!(host.selection.is_empty(), "neither ids nor tag clears the selection");
    let whole = host.call("preview", &args(json!({ "centre_view": true }))).unwrap();
    assert!(whole.as_str().unwrap().contains("viewBox=\"0 0 420 297\""), "nothing selected: the whole page");
    host.call("set_selection", &args(json!({ "tag": tag, "ids": null }))).unwrap();
    assert_eq!(host.selection, functions, "a null is left out");
    assert!(host.instructions().contains("open_page"));
}

/// A project the user is in the middle of editing in the editor.
struct Editing(Project);

impl Workspace for Editing {
    fn project(&self) -> &Project {
        &self.0
    }

    fn read(&mut self, f: &mut dyn FnMut(&mut Project) -> Result<Value, String>) -> Result<Value, String> {
        Workspace::read(&mut self.0, f)
    }

    fn run_command(&mut self, plugins: &Plugins, command: &Command, args: &Map<String, Value>) -> Result<Value, String> {
        Workspace::run_command(&mut self.0, plugins, command, args)
    }

    fn run_batch(&mut self, plugins: &Plugins, batch: &Batch) -> Result<Vec<Value>, String> {
        Workspace::run_batch(&mut self.0, plugins, batch)
    }

    fn change(&mut self, name: &str, f: &mut dyn FnMut(&mut Project) -> Result<Value, String>) -> Result<Value, String> {
        Workspace::change(&mut self.0, name, f)
    }

    fn editing(&self) -> bool {
        true
    }
}

/// While the user drags or types in the editor, no agent opens a page or selects items (the
/// editor would cancel the edit for it); reading goes on.
#[test]
fn the_editor_host_shows_nothing_while_the_user_is_editing() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut work = Editing(demo_project());
    let name = openecraft_core::structure::page_full_name(&work.0.pages[1]);
    let mut host = EditorHost::new(&plugins, &mut work, 0, Vec::new());
    for (tool, a) in [("open_page", json!({ "page": name })), ("show_items", json!({ "page": name })), ("set_selection", json!({}))] {
        assert!(host.call(tool, &args(a)).unwrap_err().contains("editing"), "{tool}");
    }
    assert_eq!((host.page, host.show.clone()), (0, None));
    assert!(host.call("preview", &Map::new()).unwrap().as_str().unwrap().starts_with("<svg"), "reading goes on");
}

/// The preview of the page open in the editor goes by its place, not its name: a page
/// named like another (or like it but for a trailing space) is still the one drawn.
#[test]
fn the_editor_preview_draws_the_open_page_even_when_others_share_its_name() {
    use openecraft_core::model::TextItem;
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    prj.pages.truncate(1);
    for name in ["1 ", "1", "2", "2"] {
        let id = prj.new_id();
        let text = prj.new_id();
        let mut page = prj.pages[0].clone();
        (page.id, page.name) = (id, name.into());
        page.symbols.clear();
        page.wires.clear();
        page.texts = vec![TextItem { id: text, text: format!("marker {}", prj.pages.len()), ..Default::default() }];
        prj.pages.push(page);
    }
    let marker = |prj: &openecraft_core::model::Project, i: usize| prj.pages[i].texts[0].id;
    for open in [1, 2, 3, 4] {
        let selected = marker(&prj, open);
        let mut host = EditorHost::new(&plugins, &mut prj, open, vec![selected]);
        for given in [json!({}), json!({ "page": null, "ids": null })] {
            let svg = host.call("preview", &args(given.clone())).unwrap();
            let svg = svg.as_str().unwrap();
            assert!(svg.contains(&format!(">marker {open}<")), "page {open} with {given}");
            assert!((1..=4).filter(|i| *i != open).all(|i| !svg.contains(&format!(">marker {i}<"))), "only page {open}");
        }
    }
}

/// The editor reads no check scheme file: it takes a scheme of the project by its name or ID, or the JSON of one.
#[test]
fn the_check_scheme_is_one_of_the_project_or_json_in_the_editor() {
    let args = |v: Value| v.as_object().unwrap().clone();
    assert!(!names_file("check", &args(serde_json::json!({ "scheme": "strict" }))), "a scheme of the project by its name");
    assert!(!names_file("check", &args(serde_json::json!({ "scheme": "{\"disabled\": []}" }))));
    assert!(!names_file("check", &args(serde_json::json!({ "pages": "1" }))));
    let check = output::find("check").unwrap();
    let scheme = host_params("check", check.params).into_iter().find(|p| p.name == "scheme").unwrap();
    assert!(scheme.help.contains("headless server") && scheme.help.contains("name or ID"));
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    prj.check_settings.add(openecraft_core::model::checks::CheckScheme { name: "strict".into(), ..Default::default() });
    let mut host = ProjectHost::new(&plugins, &mut prj);
    assert!(host.call("check", &args(json!({ "scheme": "strict" }))).unwrap()["issues"].is_array());
    assert_eq!(host.effect("check", &args(json!({ "scheme": "strict.json" }))), Some(Effect::Read));
    let unknown = host.call("check", &args(json!({ "scheme": "strict.json" }))).unwrap_err();
    assert!(unknown.contains("strict.json"), "{unknown}");
}

#[test]
fn the_editor_host_sets_and_generates_report_blocks() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let mut host = EditorHost::new(&plugins, &mut prj, 0, Vec::new());
    for name in ["set_report_scheme", "set_report_block", "generate_report_blocks"] {
        assert!(host.tools().iter().any(|t| t.name == name), "{name} is offered");
        assert_eq!(elsewhere(host.elsewhere(), name), None, "{name}");
        assert_eq!(host.effect(name, &Map::new()), Some(Effect::Change), "{name}");
    }
    host.call("set_report_scheme", &args(json!({ "name": "Short", "kind": "cable_connections", "form": { "rows": 2 } }))).unwrap();
    host.call("set_report_block", &args(json!({ "name": "Cables", "kind": "cable_connections", "scheme": "Short" }))).unwrap();
    assert_eq!(host.call("generate_report_blocks", &Map::new()).unwrap(), json!({ "pages": 2 }));
    assert!(host.project.changed);
    assert_eq!(prj.pages.iter().filter(|p| p.report.as_ref().is_some_and(|r| r.block == "Cables")).count(), 2);
}

/// `close_page` closes the tab of the page named or shown, or the other tabs; the last tab
/// stays, and a page without a tab is no tab to close (#1151).
#[test]
fn the_editor_host_closes_page_tabs() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let ids: Vec<u64> = prj.pages.iter().take(4).map(|p| p.id).collect();
    let names: Vec<String> = prj.pages.iter().map(openecraft_core::structure::page_full_name).collect();
    let mut host = EditorHost::new(&plugins, &mut prj, 1, Vec::new()).with_tabs(ids[..3].to_vec());
    assert_eq!(host.effect("close_page", &Map::new()), Some(Effect::Read));
    assert!(editor_offer().offers("close_page"));
    // A page that is not shown: the page shown stays.
    let closed = host.call("close_page", &args(json!({ "page": names[2] }))).unwrap();
    assert_eq!(closed, json!({ "closed": [names[2]], "open": [names[0], names[1]], "page": names[1] }));
    assert_eq!((host.tabs.clone(), host.closed.clone(), host.show.clone()), (vec![ids[0], ids[1]], vec![ids[2]], None));
    // The page shown: the tab in its place is shown, here the one before it.
    host.call("close_page", &Map::new()).unwrap();
    assert_eq!((host.page, host.show.clone(), host.tabs.clone()), (0, Some((0, Vec::new())), vec![ids[0]]));
    let last = host.call("close_page", &Map::new()).unwrap_err();
    assert_eq!(openecraft_api::kind_of(&last), openecraft_api::ErrorKind::Refused);
    let none = host.call("close_page", &args(json!({ "page": names[3] }))).unwrap_err();
    assert_eq!(openecraft_api::kind_of(&none), openecraft_api::ErrorKind::NotFound);
    // Every other tab.
    host.tabs = ids.clone();
    let kept = host.call("close_page", &args(json!({ "page": names[2], "others": true }))).unwrap();
    assert_eq!((host.tabs.clone(), host.page), (vec![ids[2]], 2), "the page kept is shown");
    assert_eq!(kept["open"], json!([names[2]]));
    assert!(host.call("close_page", &args(json!({ "page": names[2], "others": true }))).is_err(), "no other tab to close");
}

/// `save_project` of the editor is a change to allow; a project without a file of its own is
/// not saved (#1151).
#[test]
fn the_editor_host_saves_only_a_project_with_its_file() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let mut host = EditorHost::new(&plugins, &mut prj, 0, Vec::new());
    assert_eq!(host.effect("save_project", &Map::new()), Some(Effect::Change));
    assert!(host.tools().iter().any(|t| t.name == "save_project"));
    assert_eq!(elsewhere(host.elsewhere(), "save_project"), None);
    assert_eq!(host.call("save_project", &Map::new()).unwrap_err(), NO_FILE);
    assert!(!host.save);
    assert!(host.call("save_project", &args(json!({ "path": "x.oec" }))).is_err(), "no other file");
    assert!(host.instructions().contains("save_project") && host.instructions().contains("close_page"));
}

/// The user is editing: no page tab closes under the edit.
#[test]
fn the_editor_host_closes_no_tab_while_the_user_is_editing() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut work = Editing(demo_project());
    let ids: Vec<u64> = work.0.pages.iter().take(2).map(|p| p.id).collect();
    let mut host = EditorHost::new(&plugins, &mut work, 0, Vec::new()).with_tabs(ids);
    assert!(host.call("close_page", &Map::new()).unwrap_err().contains("editing"));
    assert!(host.closed.is_empty());
}

/// A plugin whose translator must not be asked.
struct NeverAsked;

impl openecraft_api::Plugin for NeverAsked {
    fn info(&self) -> openecraft_api::Info {
        openecraft_api::Info { id: "never".into(), name: openecraft_api::Text::Owned("Never".into()), version: "1".into(), description: openecraft_api::Text::Owned(String::new()) }
    }

    fn register(&self, reg: &mut openecraft_api::Registry) -> Result<(), String> {
        reg.translator("never", "Never", "", |_, _, _| panic!("a translator asked on the window's thread"));
        Ok(())
    }
}

/// A translator may wait for a service: the editor's agents do not run it on the window's thread, also not in a batch.
#[test]
fn the_editor_host_runs_no_translator() {
    let mut plugins = Plugins::new(Vec::<String>::new());
    plugins.add(&NeverAsked, Origin::External("never".into())).unwrap();
    let mut prj = demo_project();
    prj.languages.source = "en".into();
    prj.languages.targets = vec!["de".into()];
    let mut host = EditorHost::new(&plugins, &mut prj, 0, Vec::new());
    assert!(!host.tools().iter().any(|t| t.name == "machine_translate"));
    let e = host.call("machine_translate", &args(json!({ "language": "de" }))).unwrap_err();
    assert_eq!(openecraft_api::kind_of(&e), openecraft_api::ErrorKind::Refused);
    assert!(e.contains("Languages pane"), "{e}");
    assert!(host.call("run_translation", &args(json!({ "translator": "never" }))).unwrap_err().contains("fill_translations"));
    let batch = args(json!({ "steps": [{ "command": "machine_translate", "args": { "language": "de" } }] }));
    assert_eq!(openecraft_api::kind_of(&host.call("batch", &batch).unwrap_err()), openecraft_api::ErrorKind::Refused);
    // Nor in a program, whose other calls stay allowed.
    for code in ["oec.run_translation({ translator: 'never', dry_run: true })", "oec.machine_translate({ language: 'de' })"] {
        let e = host.call("run_code", &args(json!({ "code": code }))).unwrap_err();
        assert!(openecraft_api::kind_of(&e) == openecraft_api::ErrorKind::Refused && e.contains("Languages pane"), "{e}");
    }
    host.call("run_code", &args(json!({ "code": "oec.run_translation({ dry_run: true })" }))).unwrap();
}

/// Only the user says which plugins start: an agent has no tool that answers the question or opens it, also not as a step.
#[test]
fn the_editor_host_has_no_way_to_answer_for_a_plugin() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let mut host = EditorHost::new(&plugins, &mut prj, 0, Vec::new());
    let named: Vec<String> = host.tools().iter().map(|t| t.name.clone()).filter(|n| n.contains("trust") || n.starts_with("plugin")).collect();
    assert!(named.is_empty(), "{named:?}");
    for tool in ["plugin_trust", "plugin_install", "plugin_update", "plugin_sign", "plugin_key", "plugins"] {
        assert!(plugins.command(tool).is_none() && elsewhere(host.elsewhere(), tool).is_some(), "{tool}");
        assert!(host.call(tool, &args(json!({ "id": "notes", "digest": "00" }))).is_err(), "{tool}");
        let batch = args(json!({ "steps": [{ "command": tool, "args": { "id": "notes", "digest": "00" } }] }));
        assert!(host.call("batch", &batch).is_err(), "{tool}");
    }
}
