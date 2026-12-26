use super::*;
use crate::testing::{place, relative_bytes, run, session, Repo};
use openecraft_core::storage::merge::merge_files;

/// Merges the branch `theirs` into `ours` as git does with the merge driver, without a commit.
fn merge(repo: &Repo, ours: &str, theirs: &str) {
    repo.git(&["checkout", "-q", ours]);
    let dir = repo.dir.join("P");
    let [base, mine, other] = [&repo.git(&["merge-base", ours, theirs]), ours, theirs].map(|rev| files_at(&dir, rev, "P.oecproj", &[journal_history::DIR], &|_| false).unwrap().unwrap());
    repo.git(&["merge", "-q", "--no-commit", "--no-ff", "-s", "ours", theirs]);
    let (merged, conflicts) = merge_files(&base, &mine, &other);
    assert_eq!(conflicts, Vec::<String>::new());
    for (name, content) in merged {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    repo.git(&["add", "-A"]);
}

fn tags(s: &Session) -> Vec<String> {
    let mut tags: Vec<String> = s.project().unwrap().pages.iter().flat_map(|pg| &pg.symbols).map(|s| s.tag[s.tag.rfind('-').unwrap()..].to_string()).collect();
    tags.sort();
    tags
}

const JOINED: [&str; 6] = ["-K1", "-K2", "-K3", "-K4", "-K5", "-K5"];
const APART: [&str; 6] = ["-K1", "-K2", "-K3", "-K4", "-K5", "-K6"];

#[test]
fn a_contactor_of_both_branches_becomes_two_in_one_undo_step() {
    let Some(repo) = Repo::new("merge-renumber") else { return };
    repo.branch("a", 1, |s| place(s, 0, 300.0, None));
    repo.branch("b", 2, |s| place(s, 1, 300.0, None));
    let mut s = session();
    let open = |s: &mut Session| s.open(&repo.manifest.display().to_string()).map(|_| ()).unwrap();
    open(&mut s);
    let e = run(&mut s, "merge_renumber", json!({})).unwrap_err();
    assert!(e.contains("no merge"), "{e}");
    merge(&repo, "a", "b");
    open(&mut s);
    assert_eq!(tags(&s), JOINED, "read as one device");
    // The dry run, while the merge is under way, writes nothing.
    let before = relative_bytes(&repo.dir.join("P"));
    let dry = run(&mut s, "merge_renumber", json!({ "dry_run": true })).unwrap();
    assert_eq!((dry["changed"].as_array().unwrap().len(), &dry["left"], &dry["dry_run"]), (1, &json!([]), &json!(true)), "{dry}");
    assert!(dry["changed"][0]["from"].as_str().unwrap().ends_with("-K5") && dry["changed"][0]["to"].as_str().unwrap().ends_with("-K6"), "{dry}");
    assert_eq!(tags(&s), JOINED);
    assert!(relative_bytes(&repo.dir.join("P")) == before && !s.can_undo());
    // The same after the commit and another one.
    repo.git(&["commit", "-q", "-m", "merge"]);
    repo.git(&["commit", "-q", "--allow-empty", "-m", "later"]);
    let out = run(&mut s, "merge_renumber", json!({})).unwrap();
    assert_eq!((&out["changed"], &out["ours"], &out["theirs"]), (&dry["changed"], &json!(repo.git(&["rev-parse", "a~2"])), &json!(repo.git(&["rev-parse", "b"]))), "{out}");
    assert_eq!(tags(&s), APART);
    // The device of our side keeps its tag, and the next one goes on after both.
    assert!(s.project().unwrap().pages[0].symbols.iter().any(|x| x.tag.ends_with("-K5")));
    assert!(s.project().unwrap().pages[1].symbols[0].tag.ends_with("-K6"));
    // One step takes all of it back.
    assert_eq!(s.steps().iter().filter(|(_, name)| name == "merge_renumber").count(), 1);
    assert!(s.undo().unwrap());
    assert_eq!(tags(&s), JOINED);
    assert!(!s.can_undo());
    assert!(s.redo().unwrap());
    assert_eq!(tags(&s), APART);
    s.write_back().unwrap();
    // Written, there is nothing left to do.
    open(&mut s);
    assert_eq!(tags(&s), APART);
    let again = run(&mut s, "merge_renumber", json!({ "merge": "HEAD~1" })).unwrap();
    assert_eq!((&again["changed"], &again["left"]), (&json!([]), &json!([])), "{again}");
    assert!(run(&mut s, "merge_renumber", json!({ "merge": "start" })).unwrap_err().contains("no merge of two commits"));
}

#[test]
fn a_later_merge_beside_the_project_and_several_bases_are_told_apart() {
    let Some(repo) = Repo::new("merge-renumber-later") else { return };
    repo.branch("a", 1, |s| place(s, 0, 300.0, None));
    repo.branch("b", 2, |s| place(s, 1, 300.0, None));
    merge(&repo, "a", "b");
    repo.git(&["commit", "-q", "-m", "merge"]);
    let sides = [repo.git(&["rev-parse", "a~1"]), repo.git(&["rev-parse", "b"])];
    // A merge that brought a file beside the project alone.
    repo.git(&["checkout", "-q", "-b", "notes"]);
    std::fs::write(repo.dir.join("notes.txt"), "notes").unwrap();
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "notes"]);
    repo.git(&["checkout", "-q", "a"]);
    repo.git(&["merge", "-q", "--no-ff", "-m", "notes", "notes"]);
    repo.work(|s| {
        let out = run(s, "merge_renumber", json!({ "dry_run": true })).unwrap();
        assert_eq!([&out["ours"], &out["theirs"]], [&json!(sides[0]), &json!(sides[1])], "{out}");
        assert_eq!((out["changed"].as_array().unwrap().len(), &out["note"]), (1, &Value::Null), "{out}");
    });
    assert_eq!(several_bases(&["1".to_string()]), None);
    assert!(several_bases(&["1".to_string(), "2".to_string()]).unwrap().contains('1'));
}

#[test]
fn a_typed_tag_page_numbers_and_joined_devices_are_left_with_the_reason() {
    let Some(repo) = Repo::new("merge-renumber-typed") else { return };
    let add_page = |s: &mut Session| _ = run(s, "add_page", json!({ "name": "9" })).unwrap();
    repo.branch("a", 1, |s| {
        place(s, 0, 300.0, None);
        add_page(s);
    });
    repo.branch("typed", 2, |s| {
        place(s, 1, 300.0, Some("-K5"));
        add_page(s);
    });
    merge(&repo, "a", "typed");
    repo.git(&["commit", "-q", "-m", "merge"]);
    let left = || {
        let mut out = Value::Null;
        repo.work(|s| {
            out = run(s, "merge_renumber", json!({})).unwrap();
            assert_eq!(tags(s), JOINED);
            assert!(!s.can_undo());
        });
        assert_eq!(out["changed"], json!([]), "{out}");
        let left: Vec<(String, String)> = out["left"].as_array().unwrap().iter().map(|f| ["kind", "reason"].map(|key| f[key].as_str().unwrap().to_string()).into()).collect();
        left
    };
    let found = left();
    assert_eq!(found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["tag", "page_number"]);
    assert!(found[0].1.contains("typed"), "{found:?}");
    // The other way round our side typed it: the automatic one of the incoming side gives way.
    repo.git(&["checkout", "-q", "-b", "a2", "a~1"]);
    merge(&repo, "typed", "a2");
    repo.work(|s| {
        assert_eq!(run(s, "merge_renumber", json!({ "dry_run": true })).unwrap()["changed"].as_array().unwrap().len(), 1);
    });
    repo.git(&["commit", "-q", "-m", "merge"]);
    // A save of the merged project joins the devices for good.
    repo.work(|s| place(s, 1, 400.0, Some("-X1")));
    repo.work(|s| {
        let out = run(s, "merge_renumber", json!({})).unwrap();
        assert_eq!((&out["changed"], &out["left"][0]["kind"]), (&json!([]), &json!("tag")), "{out}");
        assert!(out["left"][0]["reason"].as_str().unwrap().contains("joined"), "{out}");
    });
}

#[test]
fn a_server_that_had_the_project_open_before_the_merge_opens_it_again_first() {
    let Some(repo) = Repo::new("merge-renumber-open") else { return };
    repo.branch("a", 1, |s| place(s, 0, 300.0, None));
    repo.branch("b", 2, |s| place(s, 1, 300.0, None));
    repo.git(&["checkout", "-q", "a"]);
    let manifest = repo.manifest.display().to_string();
    let mut s = session();
    s.hosts = true;
    s.open_as(&manifest, crate::session::Upgrade::Agreed).unwrap();
    merge(&repo, "a", "b");
    let e = run(&mut s, "merge_renumber", json!({ "dry_run": true })).unwrap_err();
    assert!(e.contains("open it again"), "{e}");
    s.open_as(&manifest, crate::session::Upgrade::Agreed).unwrap();
    let out = run(&mut s, "merge_renumber", json!({})).unwrap();
    assert_eq!((out["changed"].as_array().unwrap().len(), &out["left"]), (1, &json!([])), "{out}");
    assert_eq!(tags(&s), APART);
}

#[test]
fn a_device_on_a_protected_page_is_left_in_the_dry_run_and_the_real_one() {
    let Some(repo) = Repo::new("merge-renumber-protected") else { return };
    let two = |s: &mut Session| [0, 1].into_iter().for_each(|page| place(s, page, 300.0, None));
    repo.branch("a", 1, two);
    repo.branch("b", 2, |s| {
        two(s);
        let page = s.project().unwrap().pages[1].id;
        run(s, "set_protection", json!({ "object": format!("page:{page}") })).unwrap();
    });
    merge(&repo, "a", "b");
    repo.work(|s| {
        let dry = run(s, "merge_renumber", json!({ "dry_run": true })).unwrap();
        let out = run(s, "merge_renumber", json!({})).unwrap();
        for out in [&dry, &out] {
            assert!(out["changed"].as_array().unwrap().len() == 1 && out["changed"][0]["from"].as_str().unwrap().ends_with("-K5"), "{out}");
            assert!(out["left"].as_array().unwrap().len() == 1 && out["left"][0]["reason"].as_str().unwrap().contains("protected"), "{out}");
        }
    });
}

#[test]
fn the_files_of_a_split_project_are_compared_with_the_open_one() {
    let dir = crate::testing::temp_dir("merge-renumber-split");
    let mut prj = openecraft_core::sample::demo_project();
    let write = |prj: &openecraft_core::model::Project| {
        for (name, content) in openecraft_core::storage::split(prj).unwrap() {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
    };
    write(&prj);
    let index = dir.join(openecraft_core::storage::INDEX);
    let mut s = session();
    s.open(&index.display().to_string()).unwrap();
    assert!(s.files_as_left(&index, false).unwrap());
    prj.pages[0].description = "of the merge".into();
    write(&prj);
    assert!(!s.files_as_left(&index, false).unwrap());
}

/// The Git pane finishes a merge with conflicts: a tag both sides gave automatically is shown, then given again.
#[test]
fn a_merge_finished_with_a_side_per_value_gives_a_tag_again_that_was_shown() {
    use openecraft_git::conflicts::{finish, read, Finished};
    use openecraft_git::foreign::{foreign, Answers};
    use openecraft_git::sync::{Asked, Order};
    let Some(repo) = Repo::new("merge-finish-numbers") else { return };
    let describe = |s: &mut Session, text: &str| {
        s.edit_typed("describe", |prj| {
            let mut next = prj.clone();
            next.pages.iter_mut().take(1).for_each(|pg| pg.description = text.into());
            Ok((next, ()))
        })
        .unwrap();
    };
    repo.branch("a", 1, |s| {
        place(s, 0, 300.0, None);
        describe(s, "Ours");
    });
    repo.branch("b", 2, |s| {
        place(s, 1, 300.0, None);
        describe(s, "Theirs");
    });
    repo.git(&["checkout", "-q", "a"]);
    // Without the driver git leaves its marks in every file both sides changed.
    assert!(git(&repo.dir, &["-c", "merge.openecraft.driver=false", "merge", "-q", "b"], None).is_err());
    let dir = repo.dir.join("P");
    let seen = read(&dir, "P.oecproj").unwrap().unwrap();
    assert!(!seen.is_blocked(), "{seen:?}");
    let choices = seen.items.iter().map(|item| (item.key(), openecraft_core::storage::merge::Side::Theirs)).collect();
    let mut answers = Answers::new();
    foreign(&dir, None).unwrap().allow(&mut answers);
    let order = Order { dir: &dir, entry: "P.oecproj", program: None, answers: &answers };
    let head = repo.git(&["rev-parse", "HEAD"]);
    let Asked::Done(Finished::Numbers(numbers)) = finish(&order, &seen, &choices, &[], &|| false).unwrap() else { panic!("a number to agree to") };
    assert!(numbers.len() == 1 && numbers[0].why.is_none() && numbers[0].text.contains("-K5") && numbers[0].text.contains("-K6"), "{numbers:?}");
    assert!(repo.git(&["rev-parse", "HEAD"]) == head && read(&dir, "P.oecproj").unwrap().as_ref() == Some(&seen), "nothing changed");
    let Asked::Done(Finished::Done(done)) = finish(&order, &seen, &choices, &numbers, &|| false).unwrap() else { panic!("agreed") };
    assert_eq!((done.note, repo.git(&["status", "--porcelain"])), (None, String::new()));
    let mut s = session();
    s.open(&repo.manifest.display().to_string()).unwrap();
    assert_eq!(tags(&s), APART);
    assert_eq!(s.project().unwrap().pages[0].description, "Theirs");
    assert_eq!(run(&mut s, "merge_renumber", json!({})).unwrap()["changed"], json!([]));
}
