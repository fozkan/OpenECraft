use super::super::git;
use super::*;
use crate::testing::{relative_bytes, run, session, temp_dir};
use openecraft_core::model::{Page, PageKind, Project};
use openecraft_core::store::{ProjectFolder, ProjectFolderStore};
use openecraft_core::working_copy::Computer;

/// A git repository with a project folder `P` in it, which has -K1 to -K4, committed on the branch `start`.
struct Repo {
    dir: PathBuf,
    manifest: PathBuf,
}

impl Repo {
    /// None on a computer without git.
    fn new(name: &str) -> Option<Repo> {
        let dir = temp_dir(name);
        if let Err(e) = git(&dir, &["init", "-q"], None) {
            // CI always has git: there the test must run.
            assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
            eprintln!("skipped: no git on this computer ({e})");
            return None;
        }
        let repo = Repo { manifest: dir.join("P").join("P.oecproj"), dir };
        // Nothing of the user's own settings: name, signature and hooks.
        for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", "no-hooks"), ("core.autocrlf", "false")] {
            repo.git(&["config", key, value]);
        }
        repo.git(&["checkout", "-q", "-b", "start"]);
        let mut prj = Project::new_default();
        while prj.pages.len() < 2 {
            let id = prj.new_id();
            prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
        }
        ProjectFolderStore::create(&repo.manifest, &prj).unwrap();
        repo.work(|s| (0..4).for_each(|n| place(s, 0, 40.0 + 60.0 * n as f32, None)));
        repo.commit("start");
        Some(repo)
    }

    fn git(&self, args: &[&str]) -> String {
        String::from_utf8_lossy(&git(&self.dir, args, None).unwrap()).trim().to_string()
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    /// Runs commands on the project of the folder as the command line does.
    fn work(&self, edit: impl FnOnce(&mut Session)) {
        let mut s = session();
        s.open_as(&self.manifest.display().to_string(), crate::session::Upgrade::Agreed).unwrap();
        edit(&mut s);
        s.write_back().unwrap();
    }

    /// The work of `edit` by the working copy of the computer `computer`, committed on the new branch `name` of `start`.
    fn branch(&self, name: &str, computer: u64, edit: impl FnOnce(&mut Session)) {
        self.git(&["checkout", "-q", "-b", name, "start"]);
        let key = layout::project_key(&self.manifest).unwrap();
        self.work(|s| {
            s.edit("work", |prj| prj.work_as(&Computer::new(|| computer), &key, 100 * computer)).unwrap();
            edit(s);
        });
        self.commit(name);
    }

    fn check(&self, mut args: Value) -> Result<Value, String> {
        args["path"] = self.dir.join("P").display().to_string().into();
        run(&mut session(), "merge_check", args)
    }
}

/// Places a contactor coil on the page of index `page`, with the next free tag without `tag`.
fn place(s: &mut Session, page: usize, x: f32, tag: Option<&str>) {
    let page = s.project().unwrap().pages[page].name.clone();
    let mut args = json!({ "page": page, "symbol": "coil", "x": x, "y": 100 });
    if let Some(tag) = tag {
        args["tag"] = tag.into();
    }
    run(s, "place_symbol", args).unwrap();
}

fn of_kind<'a>(out: &'a Value, kind: &str) -> Vec<&'a Value> {
    out["findings"].as_array().unwrap().iter().filter(|f| f["kind"] == kind).collect()
}

#[test]
fn tags_both_branches_give_are_told_apart_by_their_history() {
    let Some(repo) = Repo::new("merge-check-tags") else { return };
    repo.branch("a", 1, |s| place(s, 0, 300.0, None));
    repo.branch("b", 2, |s| place(s, 1, 300.0, None));
    repo.branch("typed", 3, |s| place(s, 1, 340.0, Some("-K5")));
    let tag_on = |s: &Session| s.project().unwrap().pages.iter().flat_map(|pg| &pg.symbols).map(|s| s.tag.clone()).max().unwrap();
    repo.work(|s| assert!(tag_on(s).ends_with("-K5"), "{}", tag_on(s)));
    let marks = |out: &Value| {
        let found = of_kind(out, "tag");
        assert_eq!(found.len(), 1, "{out}");
        assert!(found[0]["tag"].as_str().unwrap().ends_with("-K5") && found[0]["of"] == "device", "{out}");
        assert_ne!(found[0]["ours"]["objects"][0]["id"], found[0]["theirs"]["objects"][0]["id"], "{out}");
        assert_eq!(found[0]["ours"]["objects"][0]["name"], found[0]["tag"], "{out}");
        assert!(found[0]["text"].as_str().unwrap().contains("-K5"), "{out}");
        [&found[0]["ours"], &found[0]["theirs"]].map(|side| side["automatic"].as_bool().unwrap())
    };
    let out = repo.check(json!({ "ours": "a", "theirs": "b" })).unwrap();
    assert_eq!(marks(&out), [true, true]);
    assert_eq!((&out["conflicts"], &out["numbers_compared"], &out["base"]), (&json!(0), &json!(true), &json!(repo.git(&["rev-parse", "start"]))), "{out}");
    assert_eq!(marks(&repo.check(json!({ "ours": "a", "theirs": "typed" })).unwrap()), [true, false]);
    // The folder has the branch `typed`.
    assert_eq!(marks(&repo.check(json!({ "theirs": "a" })).unwrap()), [false, true]);
    // In each of the required languages.
    let texts: std::collections::BTreeSet<String> = openecraft_i18n::Lang::ALL[..4]
        .iter()
        .map(|lang| openecraft_i18n::with_lang(*lang, || of_kind(&repo.check(json!({ "theirs": "a" })).unwrap(), "tag")[0]["text"].as_str().unwrap().to_string()))
        .collect();
    assert_eq!(texts.len(), 4, "{texts:?}");
}

#[test]
fn wire_and_page_numbers_edits_and_deletions_are_listed_with_their_objects() {
    let Some(repo) = Repo::new("merge-check-numbers") else { return };
    let work = |s: &mut Session, page: usize, tag: &str, text: &str| {
        let name = s.project().unwrap().pages[page].name.clone();
        run(s, "add_wire", json!({ "page": name, "points": [[100, 200], [160, 200]] })).unwrap();
        let wire = s.project().unwrap().pages[page].wires.last().unwrap().id;
        run(s, "update_wire", json!({ "page": name, "id": wire, "number": "77" })).unwrap();
        run(s, "add_page", json!({ "name": "9", "description": tag })).unwrap();
        s.edit("texts", |prj| prj.pages[0].symbols[0].label = text.into()).unwrap();
    };
    repo.branch("a", 1, |s| work(s, 0, "A", "from a"));
    repo.branch("b", 2, |s| {
        work(s, 1, "B", "from b");
        s.edit("move", |prj| prj.pages[0].symbols[1].pos.x += 5.0).unwrap();
    });
    repo.git(&["checkout", "-q", "a"]);
    // A change of the folder that is not committed counts too.
    repo.work(|s| {
        s.edit("delete", |prj| {
            prj.pages[0].symbols.remove(1);
        })
        .unwrap()
    });
    let out = repo.check(json!({ "theirs": "b" })).unwrap();
    let wire = of_kind(&out, "wire_number");
    assert_eq!((wire.len(), &wire[0]["number"], &wire[0]["ours"]["automatic"], &wire[0]["theirs"]["automatic"]), (1, &json!("77"), &json!(false), &json!(false)), "{out}");
    assert!(wire[0]["theirs"]["objects"][0]["name"].as_str().unwrap().contains("77"), "{out}");
    let page = of_kind(&out, "page_number");
    assert_eq!(page.len(), 1, "{out}");
    assert!(page[0]["number"].as_str().unwrap().ends_with('9') && page[0]["text"].as_str().unwrap().contains('9'), "{out}");
    let label = of_kind(&out, "value");
    assert!(label.iter().any(|f| f["place"].as_str().unwrap().ends_with(".label") && f["object"].as_str().unwrap().contains("-K1") && f["text"].as_str().unwrap().contains("-K1")), "{out}");
    let deleted = of_kind(&out, "deleted_by_ours");
    assert!(deleted.iter().any(|f| f["object"].as_str().is_some_and(|name| name.contains("-K2"))), "{out}");
    assert!(out["conflicts"].as_u64().unwrap() >= 2, "{out}");
}

#[test]
fn a_clean_merge_has_no_finding_and_the_check_changes_nothing() {
    let Some(repo) = Repo::new("merge-check-clean") else { return };
    repo.branch("a", 1, |s| place(s, 0, 300.0, Some("-K77")));
    repo.branch("b", 2, |s| place(s, 1, 300.0, Some("-K78")));
    let state = || (relative_bytes(&repo.dir), repo.git(&["for-each-ref"]));
    let before = state();
    let out = repo.check(json!({ "theirs": "a" })).unwrap();
    assert_eq!((&out["findings"], &out["conflicts"]), (&json!([]), &json!(0)), "{out}");
    assert_eq!(out["ours"], Value::Null, "the folder");
    // Refused, also as an option of git: no file `x` is written.
    for bad in ["no-such-branch", "--help", "--output=x", "-h"] {
        for side in ["theirs", "ours"] {
            let mut args = json!({ "theirs": "a" });
            args[side] = bad.into();
            let e = repo.check(args).unwrap_err();
            assert!(e.contains(bad), "{e}");
        }
    }
    assert!(state() == before, "the folder, the index and the branches stay as they are");

    // Through the open project; its changes have to be in the files.
    let mut s = session();
    s.open(&repo.manifest.display().to_string()).unwrap();
    assert_eq!(run(&mut s, "merge_check", json!({ "theirs": "a" })).unwrap()["findings"], json!([]));

    // Two sides that share no commit.
    repo.git(&["checkout", "-q", "--orphan", "alone"]);
    repo.commit("alone");
    assert!(repo.check(json!({ "theirs": "a" })).unwrap_err().contains("--unshallow"));

    // A merge under way: the folder is no side, a revision still is.
    repo.git(&["checkout", "-q", "b"]);
    repo.git(&["merge", "-q", "--no-commit", "--no-ff", "-s", "ours", "a"]);
    assert!(repo.check(json!({ "theirs": "a" })).unwrap_err().contains("ours"));
    assert_eq!(repo.check(json!({ "theirs": "a", "ours": "b" })).unwrap()["findings"], json!([]));
}

#[test]
fn a_file_broken_on_one_side_is_named_and_the_other_findings_stay() {
    let Some(repo) = Repo::new("merge-check-broken") else { return };
    repo.branch("a", 1, |s| place(s, 1, 300.0, None));
    let mut page = 0;
    repo.branch("b", 2, |s| {
        place(s, 1, 340.0, None);
        page = s.project().unwrap().pages[0].id;
    });
    let pages = repo.dir.join("P").join("pages");
    let file = std::fs::read_dir(&pages).unwrap().flatten().map(|e| e.path()).find(|p| {
        let content: Value = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
        content["id"] == json!(page) || p.file_stem().and_then(|s| parse_id_key(s.to_str()?)) == Some(page)
    });
    let file = file.unwrap();
    std::fs::write(&file, "<<<<<<< a\n{}\n=======\n{ }\n>>>>>>> b\n").unwrap();
    repo.commit("broken");
    let name = format!("pages/{}", file.file_name().unwrap().to_string_lossy());
    for (ours, theirs, side) in [("a", "b", "theirs"), ("b", "a", "ours")] {
        let out = repo.check(json!({ "ours": ours, "theirs": theirs })).unwrap();
        let refused = of_kind(&out, "refused");
        assert_eq!((refused.len(), &refused[0]["file"], &refused[0]["side"], &refused[0]["conflict"]), (1, &json!(name), &json!(side), &json!(false)), "{out}");
        assert_eq!((of_kind(&out, "tag").len(), &out["numbers_compared"]), (1, &json!(false)), "{out}");
    }
}

#[test]
fn a_folder_with_a_stopped_save_is_no_side() {
    let Some(repo) = Repo::new("merge-check-stopped") else { return };
    let split = repo.dir.join("S").join("S.oecp");
    std::fs::create_dir_all(split.parent().unwrap()).unwrap();
    repo.work(|s| {
        run(s, "save_project", json!({ "path": split.display().to_string() })).unwrap();
    });
    repo.commit("split");
    for (journal, project) in [("P/.save/fold.json", "P"), ("S/.oecp-save", "S")] {
        let check = |args: Value| {
            let mut args = args;
            args["path"] = repo.dir.join(project).display().to_string().into();
            run(&mut session(), "merge_check", args)
        };
        assert_eq!(check(json!({ "theirs": "start" })).unwrap()["findings"], json!([]), "{project}");
        let journal = repo.dir.join(journal);
        std::fs::create_dir_all(journal.parent().unwrap()).unwrap();
        std::fs::write(&journal, "{}").unwrap();
        assert!(check(json!({ "theirs": "start" })).unwrap_err().contains("stopped"), "{project}");
        assert_eq!(check(json!({ "theirs": "start", "ours": "HEAD" })).unwrap()["findings"], json!([]), "{project}");
        assert!(journal.exists(), "only read");
    }
}

#[test]
fn several_merge_bases_are_said() {
    let Some(repo) = Repo::new("merge-check-bases") else { return };
    repo.branch("a", 1, |s| place(s, 0, 300.0, Some("-K77")));
    repo.branch("b", 2, |s| place(s, 1, 300.0, Some("-K78")));
    let first = ["a", "b"].map(|name| repo.git(&["rev-parse", name]));
    assert!(of_kind(&repo.check(json!({ "theirs": "a" })).unwrap(), "merge_bases").is_empty());
    for (branch, other) in [("a", &first[1]), ("b", &first[0])] {
        repo.git(&["checkout", "-q", branch]);
        repo.git(&["merge", "-q", "--no-ff", "-s", "ours", "-m", "both ways", other]);
    }
    let out = repo.check(json!({ "theirs": "a" })).unwrap();
    let found = of_kind(&out, "merge_bases");
    assert_eq!(found.len(), 1, "{out}");
    let bases: Vec<&str> = found[0]["bases"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(bases.len() == 2 && first.iter().all(|commit| bases.contains(&commit.as_str())) && out["base"] == bases[0], "{out}");
}

#[test]
fn a_typed_tag_that_is_the_next_free_one_has_no_mark_whatever_places_it() {
    let dir = temp_dir("merge-check-marks").join("P");
    let manifest = dir.join("P.oecproj");
    ProjectFolderStore::create(&manifest, &Project::new_default()).unwrap();
    let mut s = session();
    s.open_as(&manifest.display().to_string(), crate::session::Upgrade::Agreed).unwrap();
    let page = s.project().unwrap().pages[0].name.clone();
    place(&mut s, 0, 40.0, None);
    place(&mut s, 0, 100.0, Some("-K2"));
    let part = |x: f32| json!({ "page": page, "part": "GEN.LMP-GN-24", "x": x, "y": 160 });
    let automatic = run(&mut s, "place_part", part(40.0)).unwrap()["tag"].as_str().unwrap().to_string();
    let typed = automatic.replace('1', "2");
    assert_ne!(typed, automatic);
    let mut args = part(100.0);
    args["tag"] = typed.into();
    run(&mut s, "place_part", args).unwrap();
    run(&mut s, "add_device_box", json!({ "page": page, "x": 200, "y": 100, "width": 48, "height": 24, "tag": "-A1" })).unwrap();
    run(&mut s, "add_device_connections", json!({ "page": page, "x": 320, "y": 100, "designations": "1", "tag": "-A2" })).unwrap();
    s.write_back().unwrap();
    let marks = merge_check::automatic_tags(&[], &journal_history::read(&fsys::Native, &dir));
    assert!(marks.len() == 2 && marks.contains(&automatic) && marks.iter().any(|tag| tag.ends_with("-K1")), "{marks:?}");
}

#[test]
fn a_folder_outside_git_and_a_folder_without_project_are_refused() {
    let dir = temp_dir("merge-check-alone");
    let e = run(&mut session(), "merge_check", json!({ "path": dir.display().to_string(), "theirs": "main" })).unwrap_err();
    assert!(e.contains("project folder"), "{e}");
    ProjectFolder::create(&dir.join("P"), &Project::new_default()).unwrap();
    let e = run(&mut session(), "merge_check", json!({ "path": dir.join("P").display().to_string(), "theirs": "main" })).unwrap_err();
    // The second: a computer without git.
    assert!(e.contains("git init") || e.contains("Cannot run git"), "{e}");
    let mut agent = session();
    agent.origin = openecraft_core::engine::Origin::Mcp;
    assert!(run(&mut agent, "merge_check", json!({ "theirs": "main" })).is_err(), "an agent has no current folder");
}

#[test]
fn a_place_names_its_innermost_object() {
    let names = [Names::from([(5, "page 1".to_string()), (12, "-K1".to_string())]), Names::from([(9, "-K9".to_string())])];
    let at = |file: &str, place: &str| object_at(file, place, &names);
    assert_eq!(at("pages/5.json", "symbols[12].pos").as_deref(), Some("-K1"));
    assert_eq!(at("pages/5.json", "symbols[9]").as_deref(), Some("-K9"), "the other side has it");
    assert_eq!(at("pages/5.json", "description").as_deref(), Some("page 1"));
    assert_eq!(at("pages/5.graphics.json", "/").as_deref(), Some("page 1"));
    assert_eq!(at("data/devices/0.0-15.json", "0.12.part").as_deref(), Some("-K1"));
    assert_eq!(at("data/property_rows/0.0-255.json", "rows[row:12.3.0].value").as_deref(), Some("-K1"));
    assert_eq!(at("library/general/part/a/12.json", "price"), None);
}
