use super::*;
use crate::engine::Origin;
use crate::fsys::{Fs, MemoryFs};
use crate::model::symlib::UserSymbol;
use crate::sample::demo_project;
use crate::store::history::{Name, Revision, Writer};
use crate::store::layout::ProjectFolderStore;
use crate::store::{Changeset, ProjectStore};
use crate::working_copy::Computer;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

// The rule alone, on sides made by hand.

fn item(kind: &str, key: &str, id: &str, hash: &str) -> Item {
    Item { standard: "general".into(), kind: kind.into(), key: key.into(), id: id.into(), hash: hash.into() }
}

fn rev(copy: &str, seq: u64, time: &str, hash: Option<&str>, prev: &[&str]) -> Revision {
    Revision { standard: "general".into(), copy: copy.into(), seq, client: "0".into(), session: format!("{copy}-s"), time: time.into(), at: history::parse_time(time), author: "ann".into(), front_end: "editor".into(), command: "edit".into(), key: "K".into(), hash: hash.map(str::to_string), prev: prev.iter().map(|p| p.to_string()).collect() }
}

fn side(items: Vec<Item>, revisions: Vec<(&str, Vec<Revision>)>) -> Side {
    let mut s = Side { items, ..Side::default() };
    for (id, list) in revisions {
        s.history.items.insert(("symbol".into(), id.into()), history::order(list));
    }
    s
}

fn case(ours: &Side, theirs: &Side) -> Case {
    let p = plan(ours, theirs);
    assert_eq!(p.rows.len(), 1, "{p:?}");
    p.rows[0].case
}

const T1: &str = "2026-12-01T10:00:00.000Z";
const T2: &str = "2026-12-02T10:00:00.000Z";
const T3: &str = "2026-12-03T10:00:00.000Z";

#[test]
fn every_row_of_the_table_of_the_rule() {
    let a = || vec![rev("aaaa0000", 1, T1, Some("h1"), &["h0"])];
    // Same hash.
    assert_eq!(case(&side(vec![item("symbol", "K", "i", "h1")], vec![]), &side(vec![item("symbol", "K", "i", "h1")], vec![])), Case::Same);
    // The project's hash in the source's chain: the source is newer, taken by default.
    let c = case(&side(vec![item("symbol", "K", "i", "h0")], vec![]), &side(vec![item("symbol", "K", "i", "h1")], vec![("i", a())]));
    assert!(c == Case::SourceNewer && c.taken_by_default());
    // The source's hash in the project's chain: the project is newer, kept.
    let c = case(&side(vec![item("symbol", "K", "i", "h1")], vec![("i", a())]), &side(vec![item("symbol", "K", "i", "h0")], vec![]));
    assert!(c == Case::OlderInSource && !c.taken_by_default());
    // Neither in the other's chain: both changed, the newer date proposed.
    let ours = side(vec![item("symbol", "K", "i", "h2")], vec![("i", vec![rev("bbbb0000", 1, T3, Some("h2"), &["h0"])])]);
    let theirs = side(vec![item("symbol", "K", "i", "h1")], vec![("i", a())]);
    let p = plan(&ours, &theirs);
    assert_eq!((p.rows[0].case, p.rows[0].proposed), (Case::BothChanged, Some("project")));
    assert_eq!((p.rows[0].project_changed.as_deref(), p.rows[0].source_changed.as_deref()), (Some(T3), Some(T1)));
    // Each in the other's chain (a revert on one side): both changed.
    let reverted = side(vec![item("symbol", "K", "i", "h0")], vec![("i", vec![rev("bbbb0000", 1, T2, Some("h1"), &["h0"]), rev("bbbb0000", 2, T3, Some("h0"), &["h1"])])]);
    assert_eq!(case(&reverted, &side(vec![item("symbol", "K", "i", "h1")], vec![("i", a())])), Case::BothChanged);
    // No entries on either side: the dates of the files, the newer proposed.
    let mut ours = side(vec![item("symbol", "K", "i", "h2")], vec![]);
    let mut theirs = side(vec![item("symbol", "K", "i", "h1")], vec![]);
    ours.times.insert(("symbol".into(), "K".into()), T1.into());
    theirs.times.insert(("symbol".into(), "K".into()), T2.into());
    let p = plan(&ours, &theirs);
    assert_eq!((p.rows[0].case, p.rows[0].proposed), (Case::NoHistory, Some("source")));
    assert!(!p.rows[0].case.taken_by_default());
    // Only in the source and removed in the project (by its ID, or by its hash under another ID).
    let removed = || vec![rev("bbbb0000", 1, T1, Some("h1"), &[]), rev("bbbb0000", 2, T2, None, &["h1"])];
    let c = case(&side(vec![], vec![("i", removed())]), &side(vec![item("symbol", "K", "i", "h1")], vec![]));
    assert!(c == Case::RemovedInProject && !c.taken_by_default());
    assert_eq!(case(&side(vec![], vec![("other", removed())]), &side(vec![item("symbol", "K", "i", "h1")], vec![])), Case::RemovedInProject);
    // Only in the source otherwise: new, taken.
    let c = case(&side(vec![], vec![]), &side(vec![item("symbol", "K", "i", "h1")], vec![]));
    assert!(c == Case::New && c.taken_by_default());
    // In the project, ended by the source with a tombstone whose previous hash is in the project's chain.
    let c = case(&side(vec![item("symbol", "K", "i", "h1")], vec![]), &side(vec![], vec![("i", removed())]));
    assert!(c == Case::RemovedInSource && !c.taken_by_default());
    // A tombstone of another revision (the project changed the item since): no row, kept.
    assert!(plan(&side(vec![item("symbol", "K", "i", "h9")], vec![]), &side(vec![], vec![("i", removed())])).rows.is_empty());
}

// Syncs of folders, on a memory file system.

fn writer(rec: &Arc<Mutex<Computer>>, now: fn() -> u64) -> Writer {
    let mut w = Writer::new(Origin::Cli, Name::Session("s".into())).with_record(rec.clone());
    w.now_ms = now;
    w.author = "ann".into();
    w
}

fn with_symbol() -> Project {
    let mut prj = demo_project();
    prj.symbols.push(UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    prj
}

fn named(prj: &Project, name: &str) -> Project {
    let mut next = prj.clone();
    next.symbols.iter_mut().find(|s| s.key == "user:x").unwrap().name = name.into();
    next
}

fn commit(fs: &Fs, manifest: &Path, before: &Project, after: &Project, w: &mut Writer) {
    let mut store = ProjectFolderStore::open_in(fs, manifest).unwrap();
    store.load().unwrap();
    store.commit_with(&Changeset::between(Some(before), after).unwrap(), Some(w)).unwrap();
}

fn load(fs: &Fs, manifest: &Path) -> Project {
    ProjectFolderStore::open_in(fs, manifest).unwrap().load().unwrap().project
}

fn copy_tree(fs: &Fs, memory: &MemoryFs, from: &Path, to: &Path) {
    for p in memory.files() {
        if let Ok(rel) = p.strip_prefix(from) {
            let target = to.join(rel);
            fs.create_dir_all(target.parent().unwrap()).unwrap();
            fs.write(&target, &memory.read(&p).unwrap()).unwrap();
        }
    }
}

fn row<'a>(answer: &'a Value, key: &str) -> Option<&'a Value> {
    answer["items"].as_array().unwrap().iter().find(|r| r["key"] == key)
}

fn hash(prj: &Project, key: &str) -> Item {
    library::items(prj).unwrap().items.into_iter().find(|i| i.kind == "symbol" && i.key == key).unwrap()
}

/// Syncs `prj` in the folder of `manifest` from `source` and writes the take with `w` as the
/// front ends do; gives the answer and the project.
fn sync_and_save(fs: &Fs, manifest: &Path, prj: &Project, source: &Path, take: &[&str], w: &mut Writer) -> (Value, Project) {
    let take: Vec<String> = take.iter().map(|t| t.to_string()).collect();
    let out = sync(&**fs, prj, manifest.parent(), source, false, &take).unwrap();
    let next = match out.taken {
        Some((next, notes)) => {
            let mut next = next;
            // The fix-up of the IDs both front ends run after an edit.
            next.follow_library_ids(prj);
            w.note_sync(notes);
            w.command = "sync_library".into();
            commit(fs, manifest, prj, &next, w);
            next
        }
        None => prj.clone(),
    };
    (out.answer, next)
}

struct Pair {
    memory: Arc<MemoryFs>,
    fs: Fs,
    rec: Arc<Mutex<Computer>>,
    original: PathBuf,
    copy: PathBuf,
}

/// A project folder `original` with the symbol `user:x` and a copy of it made by hand.
fn pair(name: &str) -> (Pair, Project) {
    let memory = MemoryFs::shared();
    let fs: Fs = memory.clone();
    let original = PathBuf::from(format!("/mem/{name}/original/Plant.oecproj"));
    let copy = PathBuf::from(format!("/mem/{name}/copy/Plant.oecproj"));
    let prj = with_symbol();
    ProjectFolderStore::create_in(&fs, &original, &prj).unwrap();
    copy_tree(&fs, &memory, original.parent().unwrap(), copy.parent().unwrap());
    let prj = load(&fs, &original);
    (Pair { memory, fs, rec: Arc::default(), original, copy }, prj)
}

#[test]
fn an_older_copy_is_kept_and_reported_and_the_newer_one_taken_with_one_entry_of_the_sync() {
    let (p, prj) = pair("older");
    let (o_dir, c_dir) = (p.original.parent().unwrap().to_path_buf(), p.copy.parent().unwrap().to_path_buf());
    // The copy edits the symbol twice.
    let mut wc = writer(&p.rec, || 1_000);
    let (c1, c2) = (named(&prj, "X 1"), named(&prj, "X 2"));
    commit(&p.fs, &p.copy, &prj, &c1, &mut wc);
    commit(&p.fs, &p.copy, &c1, &c2, &mut wc);
    drop(wc);

    // The copy synchronized from the original, which holds the older revision: kept, reported.
    let mut wc = writer(&p.rec, || 2_000);
    let (answer, after) = sync_and_save(&p.fs, &p.copy, &c2, &o_dir, &[], &mut wc);
    let r = row(&answer, "user:x").unwrap();
    assert_eq!((r["case"].as_str(), r["taken"].as_bool()), (Some("older_in_source"), Some(false)), "{answer}");
    assert_eq!(after, c2);
    assert_eq!(answer["taken"], 0);

    // The original synchronized from the copy: taken.
    let mut wo = writer(&p.rec, || 3_000);
    let (answer, taken) = sync_and_save(&p.fs, &p.original, &prj, &c_dir, &[], &mut wo);
    let r = row(&answer, "user:x").unwrap();
    assert_eq!((r["case"].as_str(), r["taken"].as_bool()), (Some("source_newer"), Some(true)), "{answer}");
    assert_eq!(taken.symbols.iter().find(|s| s.key == "user:x").unwrap().name, "X 2");
    assert_eq!(load(&p.fs, &p.original), taken, "the take is in the folder");
    assert_eq!(hash(&taken, "user:x").hash, hash(&c2, "user:x").hash);
    // Exactly one entry of the take, after the copied revisions of the copy.
    let h = history::library(&*p.fs, &o_dir);
    let revisions = h.revisions("symbol", &hash(&prj, "user:x").id);
    let own: Vec<&Revision> = revisions.iter().filter(|r| Some(r.copy.as_str()) == wo.copy()).collect();
    assert_eq!(own.len(), 1, "{revisions:?}");
    assert_eq!((own[0].command.as_str(), own[0].hash.as_ref(), own[0].prev.clone()), ("sync_library", Some(&hash(&c2, "user:x").hash), vec![hash(&prj, "user:x").hash]));
    assert_eq!(revisions.len(), 3, "the copy's two revisions are copied: {revisions:?}");
    assert_eq!(revisions.last().unwrap().command, "sync_library", "the take follows the copied revisions");
    assert!(wo.synced().is_empty());

    // A second sync with the same source finds nothing to do.
    let (again, same) = sync_and_save(&p.fs, &p.original, &taken, &c_dir, &[], &mut wo);
    assert!(row(&again, "user:x").is_none() && again["taken"] == 0, "{again}");
    assert_eq!(same, taken);

    // An undo of the take writes one entry back; the next sync reports the source as older.
    let before = history::library(&*p.fs, &o_dir).revisions("symbol", &hash(&prj, "user:x").id).len();
    wo.command = "undo".into();
    commit(&p.fs, &p.original, &taken, &prj, &mut wo);
    let revisions = history::library(&*p.fs, &o_dir).revisions("symbol", &hash(&prj, "user:x").id).to_vec();
    assert_eq!(revisions.len(), before + 1);
    assert_eq!(revisions.last().unwrap().prev, vec![hash(&c2, "user:x").hash]);
    let (answer, _) = sync_and_save(&p.fs, &p.original, &prj, &c_dir, &[], &mut wo);
    assert_eq!(row(&answer, "user:x").unwrap()["case"], "older_in_source", "{answer}");
    // `take` brings it again.
    let (answer, again) = sync_and_save(&p.fs, &p.original, &prj, &c_dir, &["symbol:user:x"], &mut wo);
    assert_eq!(row(&answer, "user:x").unwrap()["taken"], true);
    assert_eq!(hash(&again, "user:x").hash, hash(&c2, "user:x").hash);
    drop(p.memory);
}

#[test]
fn a_state_the_project_went_back_to_is_replaced_only_when_named() {
    let (p, prj) = pair("went-back");
    let c_dir = p.copy.parent().unwrap().to_path_buf();
    let (one, two, three) = (named(&prj, "X 1"), named(&prj, "X 2"), named(&prj, "X 3"));
    let mut wc = writer(&p.rec, || 1_000);
    commit(&p.fs, &p.copy, &prj, &one, &mut wc);
    // An edit of its own that the project took back is no decision against the source.
    let mut wo = writer(&p.rec, || 2_000);
    let own = named(&prj, "X own");
    commit(&p.fs, &p.original, &prj, &own, &mut wo);
    commit(&p.fs, &p.original, &own, &prj, &mut wo);
    let (answer, taken) = sync_and_save(&p.fs, &p.original, &prj, &c_dir, &[], &mut wo);
    assert_eq!(row(&answer, "user:x").unwrap()["taken"], true, "{answer}");
    // The sync undone, and the source goes on.
    wo.command = "undo".into();
    commit(&p.fs, &p.original, &taken, &prj, &mut wo);
    commit(&p.fs, &p.copy, &one, &two, &mut wc);
    let (answer, kept) = sync_and_save(&p.fs, &p.original, &prj, &c_dir, &[], &mut wo);
    let r = row(&answer, "user:x").unwrap();
    assert_eq!((r["case"].as_str(), r["taken"].as_bool(), r["proposed"].as_str()), (Some("both_changed"), Some(false), Some("project")), "{answer}");
    assert!(r["uncertain"].as_str().unwrap().contains("ann") && answer["notes"].to_string().contains("user:x"), "{answer}");
    assert_eq!(kept, prj);
    // Named it is taken, and what the source makes of it comes unasked again.
    let (_, taken) = sync_and_save(&p.fs, &p.original, &prj, &c_dir, &["symbol:user:x"], &mut wo);
    assert_eq!(hash(&taken, "user:x").hash, hash(&two, "user:x").hash);
    commit(&p.fs, &p.copy, &two, &three, &mut wc);
    let (answer, taken) = sync_and_save(&p.fs, &p.original, &taken, &c_dir, &[], &mut wo);
    assert!(row(&answer, "user:x").unwrap()["case"] == "source_newer" && answer["notes"] == json!([]), "{answer}");
    assert_eq!(hash(&taken, "user:x").hash, hash(&three, "user:x").hash);
}

#[test]
fn an_undone_sync_is_not_proposed_by_its_date_and_a_source_that_went_back_is() {
    let line = |copy: &str, seq: u64, time: &str, hash: &str, prev: &[&str]| rev(copy, seq, time, Some(hash), prev);
    // The project's own edit d, the source's b taken by name and undone; the source goes on to c, with the newer date.
    let b = || line("aaaa0000", 1, T1, "b", &["a"]);
    let ours = side(vec![item("symbol", "K", "i", "d")], vec![("i", vec![line("bbbb0000", 1, T1, "d", &["a"]), b(), line("bbbb0000", 2, T2, "b", &["b", "d"]), line("bbbb0000", 3, T2, "d", &["b"])])]);
    let theirs = side(vec![item("symbol", "K", "i", "c")], vec![("i", vec![b(), line("aaaa0000", 2, T3, "c", &["b"])])]);
    let p = plan(&ours, &theirs);
    assert!(p.rows[0].case == Case::BothChanged && p.rows[0].proposed == Some("project") && p.rows[0].warning().is_some(), "{p:?}");
    // Without the sync, changed on both sides: the newer date.
    let own = side(vec![item("symbol", "K", "i", "d")], vec![("i", vec![line("bbbb0000", 1, T1, "d", &["a"])])]);
    let p = plan(&own, &theirs);
    assert!(p.rows[0].case == Case::BothChanged && p.rows[0].proposed == Some("source") && p.rows[0].warning().is_none(), "{p:?}");
    // The project took b, and the source went back to a.
    let ours = side(vec![item("symbol", "K", "i", "b")], vec![("i", vec![b(), line("bbbb0000", 1, T2, "b", &["a"])])]);
    let theirs = side(vec![item("symbol", "K", "i", "a")], vec![("i", vec![b(), line("aaaa0000", 2, T3, "a", &["b"])])]);
    let p = plan(&ours, &theirs);
    assert!(p.rows[0].case == Case::BothChanged && p.rows[0].proposed == Some("source") && p.rows[0].warning().is_none(), "{p:?}");
}

#[test]
fn nothing_is_taken_unasked_while_the_projects_history_cannot_be_read_whole() {
    let newer = || vec![rev("aaaa0000", 1, T2, Some("h1"), &["h0"])];
    let theirs = side(vec![item("symbol", "K", "i", "h1"), item("symbol", "N", "n", "h1")], vec![("i", newer())]);
    let mut ours = side(vec![item("symbol", "K", "i", "h0")], vec![]);
    assert!(plan(&ours, &theirs).rows.iter().all(|r| r.by_default));
    let gaps: [fn(&mut LibraryHistory); 3] = [|h| h.unread = 1, |h| h.damaged = 1, |h| h.newer = 1];
    for gap in gaps {
        ours.history = LibraryHistory::default();
        gap(&mut ours.history);
        let p = plan(&ours, &theirs);
        assert_eq!(p.rows.iter().map(|r| r.case).collect::<Vec<_>>(), [Case::SourceNewer, Case::New]);
        assert!(p.rows.iter().all(|r| !r.by_default && !r.followed() && r.warning().is_some()), "{p:?}");
    }
    // Neither side has revisions: not proposed by the date of the file.
    let mut undated = side(vec![item("symbol", "K", "i", "h1")], vec![]);
    ours.times.insert(("symbol".into(), "K".into()), T1.into());
    undated.times.insert(("symbol".into(), "K".into()), T2.into());
    let p = plan(&ours, &undated);
    assert_eq!((p.rows[0].case, p.rows[0].proposed), (Case::NoHistory, Some("project")));

    // Through the tool: a damaged line in the folder's history.
    let (p, prj) = pair("gaps");
    let c_dir = p.copy.parent().unwrap().to_path_buf();
    commit(&p.fs, &p.copy, &prj, &named(&prj, "X 1"), &mut writer(&p.rec, || 1_000));
    let segment = p.original.parent().unwrap().join(history::DIR).join("0").join("2026-12-01-cccc0000-s.jsonl");
    p.fs.create_dir_all(segment.parent().unwrap()).unwrap();
    p.fs.write(&segment, b"{ damaged\n").unwrap();
    let (answer, after) = sync_and_save(&p.fs, &p.original, &prj, &c_dir, &[], &mut writer(&p.rec, || 2_000));
    assert!(answer["taken"] == 0 && after == prj, "{answer}");
    assert_eq!(answer["notes"].as_array().unwrap().len(), 2, "the item and why: {answer}");
}

#[test]
fn a_state_not_in_the_projects_history_is_replaced_only_when_named() {
    // Changed back by hand to a state the source has had: its last revision is another one.
    let ours = side(vec![item("symbol", "K", "i", "h0")], vec![("i", vec![rev("bbbb0000", 1, T1, Some("h9"), &["h0"])])]);
    let theirs = side(vec![item("symbol", "K", "i", "h1")], vec![("i", vec![rev("aaaa0000", 1, T2, Some("h1"), &["h0"])])]);
    let p = plan(&ours, &theirs);
    assert!(p.rows[0].case == Case::SourceNewer && !p.rows[0].by_default && !p.rows[0].followed() && p.rows[0].warning().is_some(), "{p:?}");
    // Without any revision there is nothing to go by: the items a project started with are taken as before.
    let p = plan(&side(ours.items.clone(), vec![]), &theirs);
    assert!(p.rows[0].by_default && p.rows[0].uncertain.is_none(), "{p:?}");
}

#[test]
fn a_diverged_take_names_both_previous_hashes() {
    let (p, prj) = pair("diverged");
    let c_dir = p.copy.parent().unwrap().to_path_buf();
    let (mut wc, mut wo) = (writer(&p.rec, || 1_000), writer(&p.rec, || 2_000));
    let ours = named(&prj, "Ours");
    let theirs = named(&prj, "Theirs");
    commit(&p.fs, &p.copy, &prj, &theirs, &mut wc);
    commit(&p.fs, &p.original, &prj, &ours, &mut wo);
    // A dry run takes nothing; without a decision it stays.
    let dry = sync(&*p.fs, &ours, p.original.parent(), &c_dir, true, &[]).unwrap();
    let r = row(&dry.answer, "user:x").unwrap();
    assert_eq!((r["case"].as_str(), r["taken"].as_bool(), r["proposed"].as_str()), (Some("both_changed"), Some(false), Some("project")), "{}", dry.answer);
    assert!(dry.taken.is_none());
    let (_, kept) = sync_and_save(&p.fs, &p.original, &ours, &c_dir, &[], &mut wo);
    assert_eq!(kept, ours);
    // Taken by `take`: one entry naming the project's hash and the source's head.
    let (_, taken) = sync_and_save(&p.fs, &p.original, &ours, &c_dir, &["symbol:user:x"], &mut wo);
    assert_eq!(hash(&taken, "user:x").hash, hash(&theirs, "user:x").hash);
    let h = history::library(&*p.fs, p.original.parent().unwrap());
    let last = h.revisions("symbol", &hash(&prj, "user:x").id).last().unwrap().clone();
    assert_eq!(last.command, "sync_library");
    assert_eq!(last.prev, vec![hash(&ours, "user:x").hash, hash(&theirs, "user:x").hash]);
    assert!(sync(&*p.fs, &ours, p.original.parent(), &c_dir, true, &["symbol:nothing".into()]).is_err(), "an unknown name is refused");
}

#[test]
fn removals_are_not_undone_by_a_sync() {
    let (p, prj) = pair("removed");
    let (o_dir, c_dir) = (p.original.parent().unwrap().to_path_buf(), p.copy.parent().unwrap().to_path_buf());
    let mut wo = writer(&p.rec, || 1_000);
    // The project removed the symbol; the copy still has it: it is not brought back.
    let mut gone = prj.clone();
    gone.symbols.retain(|s| s.key != "user:x");
    commit(&p.fs, &p.original, &prj, &gone, &mut wo);
    let (answer, after) = sync_and_save(&p.fs, &p.original, &gone, &c_dir, &[], &mut wo);
    assert_eq!(row(&answer, "user:x").unwrap()["case"], "removed_in_project", "{answer}");
    assert_eq!(after, gone);
    // Seen from the copy, the original removed it: reported and kept, removed only when chosen.
    let mut wc = writer(&p.rec, || 2_000);
    let (answer, kept) = sync_and_save(&p.fs, &p.copy, &prj, &o_dir, &[], &mut wc);
    let r = row(&answer, "user:x").unwrap();
    assert_eq!((r["case"].as_str(), r["taken"].as_bool()), (Some("removed_in_source"), Some(false)), "{answer}");
    assert_eq!(kept, prj);
    let (_, removed) = sync_and_save(&p.fs, &p.copy, &prj, &o_dir, &["symbol:user:x"], &mut wc);
    assert!(!removed.symbols.iter().any(|s| s.key == "user:x"));
    let h = history::library(&*p.fs, &c_dir);
    let last = h.revisions("symbol", &hash(&prj, "user:x").id).last().unwrap().clone();
    assert_eq!((last.command.as_str(), last.hash.as_ref()), ("sync_library", None));
}

#[test]
fn an_item_matched_by_key_keeps_the_projects_id_and_a_new_item_comes_with_its_own() {
    let memory = MemoryFs::shared();
    let fs: Fs = memory.clone();
    let (ours_m, lib_m) = (PathBuf::from("/mem/key/plant/Plant.oecproj"), PathBuf::from("/mem/key/company/Company.oecproj"));
    let prj = with_symbol();
    ProjectFolderStore::create_in(&fs, &ours_m, &prj).unwrap();
    let mut company = named(&prj, "Company X");
    company.library_ids.entry("symbol".into()).or_default().insert("user:x".into(), "0193a4c2-0000-7000-8000-000000000001".into());
    company.symbols.push(UserSymbol { key: "user:new".into(), name: "New".into(), ..Default::default() });
    ProjectFolderStore::create_in(&fs, &lib_m, &company).unwrap();
    let prj = load(&fs, &ours_m);
    let company = load(&fs, &lib_m);
    let out = sync(&*fs, &prj, ours_m.parent(), &lib_m, false, &["symbol:user:x".into()]).unwrap();
    let r = row(&out.answer, "user:x").unwrap();
    assert_eq!(r["case"], "no_history", "{}", out.answer);
    assert_ne!(r["project_id"], r["source_id"]);
    assert_eq!(row(&out.answer, "user:new").unwrap()["case"], "new");
    let (next, notes) = out.taken.unwrap();
    assert_eq!(notes.len(), 2);
    assert_eq!(hash(&next, "user:x").id, hash(&prj, "user:x").id, "matched by key: the project's ID");
    assert_eq!(hash(&next, "user:x").hash, hash(&company, "user:x").hash);
    assert_eq!(hash(&next, "user:new").id, hash(&company, "user:new").id, "a new item keeps its ID");
    // A library folder without a manifest is a source too; a folder without one is refused.
    let lib_only = PathBuf::from("/mem/key/library-only");
    for f in memory.files() {
        if let Ok(rel) = f.strip_prefix(lib_m.parent().unwrap()) {
            if rel.starts_with(library::DIR) {
                fs.create_dir_all(lib_only.join(rel).parent().unwrap()).unwrap();
                fs.write(&lib_only.join(rel), &memory.read(&f).unwrap()).unwrap();
            }
        }
    }
    let out = sync(&*fs, &prj, ours_m.parent(), &lib_only, true, &[]).unwrap();
    assert_eq!(row(&out.answer, "user:new").unwrap()["case"], "new");
    assert!(sync(&*fs, &prj, ours_m.parent(), Path::new("/mem/key"), true, &[]).is_err());
}

#[test]
fn a_take_never_overwrites_a_kept_item_that_holds_its_key() {
    let memory = MemoryFs::shared();
    let fs: Fs = memory.clone();
    let (original, copy) = (PathBuf::from("/mem/held/original/Plant.oecproj"), PathBuf::from("/mem/held/copy/Plant.oecproj"));
    let (id_a, id_b) = ("0193a4c2-0000-7000-8000-00000000000a", "0193a4c2-0000-7000-8000-00000000000b");
    let mut prj = demo_project();
    for key in ["user:a", "user:b"] {
        prj.symbols.push(UserSymbol { key: key.into(), name: key.into(), ..Default::default() });
    }
    let ids = prj.library_ids.entry("symbol".into()).or_default();
    ids.insert("user:a".into(), id_a.into());
    ids.insert("user:b".into(), id_b.into());
    ProjectFolderStore::create_in(&fs, &original, &prj).unwrap();
    copy_tree(&fs, &memory, original.parent().unwrap(), copy.parent().unwrap());
    let prj = load(&fs, &original);
    // The copy removes user:b and renames user:a to user:b.
    let mut renamed = prj.clone();
    renamed.symbols.retain(|s| s.key != "user:b");
    renamed.symbols.iter_mut().find(|s| s.key == "user:a").unwrap().key = "user:b".into();
    let ids = renamed.library_ids.get_mut("symbol").unwrap();
    ids.remove("user:a");
    ids.insert("user:b".into(), id_a.into());
    let rec = Arc::default();
    let mut wc = writer(&rec, || 1_000);
    commit(&fs, &copy, &prj, &renamed, &mut wc);
    let c_dir = copy.parent().unwrap().to_path_buf();

    let mut wo = writer(&rec, || 2_000);
    let out = sync(&*fs, &prj, original.parent(), &c_dir, true, &[]).unwrap();
    let rows = out.answer["items"].as_array().unwrap();
    let a = rows.iter().find(|r| r["project_id"] == id_a).unwrap();
    assert_eq!((a["case"].as_str(), a["held_by"].as_str(), a["taken"].as_bool()), (Some("source_newer"), Some(id_b), Some(false)), "{}", out.answer);
    let b = rows.iter().find(|r| r["project_id"] == id_b).unwrap();
    assert_eq!((b["case"].as_str(), b["taken"].as_bool()), (Some("removed_in_source"), Some(false)), "{}", out.answer);
    // A plain sync keeps both: the item removed in the source is not lost through the rename.
    let (_, kept) = sync_and_save(&fs, &original, &prj, &c_dir, &[], &mut wo);
    assert_eq!(kept, prj);
    // Both rows taken: the rename and the removal.
    let (_, taken) = sync_and_save(&fs, &original, &prj, &c_dir, &["symbol:user:b"], &mut wo);
    let keys: Vec<(&str, &str)> = taken.symbols.iter().filter(|s| s.key.starts_with("user:")).map(|s| (s.key.as_str(), s.name.as_str())).collect();
    assert_eq!(keys, vec![("user:b", "user:a")]);
    assert_eq!(hash(&taken, "user:b").id, id_a);

    // The project added its own user:b (no row of the source's): the rename is refused, not taken.
    let mut own = prj.clone();
    own.symbols.retain(|s| s.key != "user:b");
    own.symbols.push(UserSymbol { key: "user:b".into(), name: "Own".into(), ..Default::default() });
    own.library_ids.get_mut("symbol").unwrap().insert("user:b".into(), "0193a4c2-0000-7000-8000-0000000000ff".into());
    let out = sync(&*fs, &own, None, &c_dir, false, &[]).unwrap();
    assert!(out.taken.is_none(), "{}", out.answer);
    assert!(sync(&*fs, &own, None, &c_dir, false, &["symbol:user:b".into()]).is_err());
}

#[test]
fn a_new_item_with_the_id_derived_from_its_key_keeps_it_through_the_fix_up_of_the_ids() {
    let memory = MemoryFs::shared();
    let fs: Fs = memory.clone();
    let (ours_m, lib_m) = (PathBuf::from("/mem/derived/plant/Plant.oecproj"), PathBuf::from("/mem/derived/company/Company.oecproj"));
    let prj = with_symbol();
    ProjectFolderStore::create_in(&fs, &ours_m, &prj).unwrap();
    let mut company = prj.clone();
    company.symbols.push(UserSymbol { key: "user:new".into(), name: "New".into(), ..Default::default() });
    ProjectFolderStore::create_in(&fs, &lib_m, &company).unwrap();
    let prj = load(&fs, &ours_m);
    let company = load(&fs, &lib_m);
    assert_eq!(hash(&company, "user:new").id, Project::derived_library_id("symbol", "user:new"));
    let (mut next, _) = sync(&*fs, &prj, ours_m.parent(), &lib_m, false, &[]).unwrap().taken.unwrap();
    // What both front ends run after an edit.
    next.follow_library_ids(&prj);
    assert_eq!(hash(&next, "user:new").id, hash(&company, "user:new").id);
}

#[test]
fn older_names_the_incoming_items_whose_hash_is_an_earlier_revision_of_the_projects() {
    let (p, prj) = pair("by-name");
    let dir = p.original.parent().unwrap().to_path_buf();
    // No history yet: nothing is older.
    assert!(older(&*p.fs, &dir, &prj, &named(&prj, "X 0")).unwrap().is_empty());
    let mut w = writer(&p.rec, || 1_000);
    let (x1, x2) = (named(&prj, "X 1"), named(&prj, "X 2"));
    commit(&p.fs, &p.original, &prj, &x1, &mut w);
    commit(&p.fs, &p.original, &x1, &x2, &mut w);
    let symbol = ("symbol".to_string(), "user:x".to_string());
    // An earlier revision, the first one included, is older; the current one and an unknown one are not.
    assert_eq!(older(&*p.fs, &dir, &x2, &x1).unwrap(), BTreeSet::from([symbol.clone()]));
    assert_eq!(older(&*p.fs, &dir, &x2, &prj).unwrap(), BTreeSet::from([symbol]));
    assert!(older(&*p.fs, &dir, &x2, &x2).unwrap().is_empty());
    assert!(older(&*p.fs, &dir, &x2, &named(&prj, "X 3")).unwrap().is_empty());
    drop(p.memory);
}

#[test]
fn a_company_check_scheme_is_copied_with_its_id_and_a_later_change_shows_in_the_sync() {
    use crate::model::checks::CheckScheme;
    let memory = MemoryFs::shared();
    let fs: Fs = memory.clone();
    let (ours_m, lib_m) = (PathBuf::from("/mem/schemes/plant/Plant.oecproj"), PathBuf::from("/mem/schemes/company/Company.oecproj"));
    let prj = demo_project();
    ProjectFolderStore::create_in(&fs, &ours_m, &prj).unwrap();
    let mut company = prj.clone();
    let id = company.check_settings.add(CheckScheme { name: "Strict".into(), origin: "company".into(), ..Default::default() });
    company.check_settings.schemes[0].change("cables", |e| e.enabled = false);
    ProjectFolderStore::create_in(&fs, &lib_m, &company).unwrap();
    let company = load(&fs, &lib_m);

    // The project takes the company's scheme, with its ID and level, and uses it.
    let prj = load(&fs, &ours_m);
    let mut w = writer(&Arc::default(), || 1_000);
    let (answer, taken) = sync_and_save(&fs, &ours_m, &prj, &lib_m, &[], &mut w);
    assert_eq!(row(&answer, "Strict").unwrap()["case"], "new", "{answer}");
    let copy = taken.check_scheme("Strict").unwrap();
    assert_eq!((copy.id.as_str(), copy.origin.as_str()), (id.as_str(), "company"));
    let mut used = taken.clone();
    used.check_settings.scheme_id = id.clone();
    commit(&fs, &ours_m, &taken, &used, &mut w);

    // The project opens and checks without the company's folder.
    for p in memory.files().into_iter().filter(|p| p.starts_with("/mem/schemes/company")) {
        fs.remove_file(&p).unwrap();
    }
    let alone = load(&fs, &ours_m);
    assert_eq!(alone.checks().scheme.map(|s| s.name.as_str()), Some("Strict"));
    assert!(!alone.checks().is_enabled("cables"));

    // The company renames the scheme and switches another check off: the sync shows it as changed, matched by its ID.
    let lib_m = PathBuf::from("/mem/schemes/company2/Company.oecproj");
    ProjectFolderStore::create_in(&fs, &lib_m, &company).unwrap();
    let company = load(&fs, &lib_m);
    let mut changed = company.clone();
    let s = changed.check_settings.schemes.iter_mut().find(|s| s.id == id).unwrap();
    s.name = "Strict 2".into();
    s.change("devices", |e| e.enabled = false);
    let mut wl = writer(&Arc::default(), || 2_000);
    commit(&fs, &lib_m, &company, &changed, &mut wl);
    let dry = sync(&*fs, &alone, ours_m.parent(), &lib_m, true, &[]).unwrap().answer;
    let r = row(&dry, "Strict 2").unwrap_or_else(|| panic!("{dry}"));
    assert_eq!((r["case"].as_str(), r["project_key"].as_str(), r["project_id"].as_str()), (Some("source_newer"), Some("Strict"), Some(id.as_str())), "{dry}");
    // Taken, the project still uses it: the reference is its ID, not its name.
    let (_, after) = sync_and_save(&fs, &ours_m, &alone, &lib_m, &[], &mut w);
    let active = after.checks().scheme.unwrap();
    assert_eq!((active.id.as_str(), active.name.as_str()), (id.as_str(), "Strict 2"));
    assert!(!after.checks().is_enabled("devices"));
}

/// A bundle is taken with the schemes it names, also one the project had removed, and works without the library.
#[test]
fn a_workflow_bundle_is_taken_with_its_schemes() {
    use crate::model::comparison::ComparisonScheme;
    use crate::model::workflow_bundle::WorkflowBundle;
    let (p, prj) = pair("bundles");
    let (mut w, mut wc) = (writer(&p.rec, || 1_000), writer(&p.rec, || 2_000));
    let mut first = load(&p.fs, &p.copy);
    let before = first.clone();
    first.comparison_schemes.push(ComparisonScheme { name: "By tag".into(), ..Default::default() });
    first.follow_library_ids(&before);
    commit(&p.fs, &p.copy, &before, &first, &mut wc);
    let (_, taken) = sync_and_save(&p.fs, &p.original, &prj, &p.copy, &[], &mut w);
    let mut without = taken.clone();
    without.comparison_schemes.clear();
    without.follow_library_ids(&taken);
    commit(&p.fs, &p.original, &taken, &without, &mut w);
    let without = load(&p.fs, &p.original);
    let (answer, kept) = sync_and_save(&p.fs, &p.original, &without, &p.copy, &[], &mut w);
    assert_eq!(row(&answer, "By tag").unwrap()["taken"], false, "{answer}");
    let company = load(&p.fs, &p.copy);
    let mut bundled = company.clone();
    let schemes = [("comparison_scheme".to_string(), bundled.scheme_named("comparison_scheme", "By tag").unwrap())].into();
    bundled.scheme_bundles.bundles.push(WorkflowBundle { name: "Supplier".into(), schemes, ..Default::default() });
    bundled.follow_library_ids(&company);
    commit(&p.fs, &p.copy, &company, &bundled, &mut wc);
    let (answer, mut taken) = sync_and_save(&p.fs, &p.original, &kept, &p.copy, &[], &mut w);
    for name in ["Supplier", "By tag"] {
        assert_eq!(row(&answer, name).unwrap()["taken"], true, "{name}: {answer}");
    }
    let bundle = taken.scheme_bundles.bundles[0].clone();
    taken.use_workflow_bundle(&bundle).unwrap();
    assert_eq!(taken.scheme_in_use("comparison_scheme").as_deref(), Some("By tag"));
}

#[test]
fn the_diff_lists_changed_added_and_removed_fields_by_their_paths() {
    let before = json!({ "name": "X", "item": { "w": 10, "lines": [{ "to": [0, 1] }, { "to": [2, 3] }], "gone": true } });
    let after = json!({ "name": "X 2", "item": { "w": 10, "lines": [{ "to": [0, 5] }], "new": "n" } });
    let fields: Vec<(String, Option<Value>, Option<Value>)> = diff(&before, &after).into_iter().map(|f| (f.path, f.before, f.after)).collect();
    assert_eq!(
        fields,
        vec![
            ("item.gone".into(), Some(json!(true)), None),
            ("item.lines[0].to[1]".into(), Some(json!(1)), Some(json!(5))),
            ("item.lines[1]".into(), Some(json!({ "to": [2, 3] })), None),
            ("item.new".into(), None, Some(json!("n"))),
            ("name".into(), Some(json!("X")), Some(json!("X 2"))),
        ]
    );
    assert!(diff(&before, &before).is_empty());
}

#[test]
fn a_changed_drawing_of_a_macro_is_one_field_of_its_diff() {
    let m: Macro = serde_json::from_value(json!({"name": "M", "clip": {"texts": [{"id": 1, "text": "a"}]}, "parameters": [{"name": "power"}], "variants": [{"name": "B"}]})).unwrap();
    assert!(macro_diff(&m, &m).is_empty());
    let mut n = m.clone();
    n.clip.texts[0].text = "b".into();
    n.description = "Newer".into();
    let paths: Vec<String> = macro_diff(&m, &n).into_iter().map(|f| f.path).collect();
    assert_eq!(paths, ["clip", "description"]);
}

#[test]
fn a_newer_item_of_the_master_is_offered_with_its_diff_and_a_new_one_with_every_field() {
    let (p, prj) = pair("diff");
    let c_dir = p.copy.parent().unwrap().to_path_buf();
    let mut wc = writer(&p.rec, || 1_000);
    let mut changed = named(&prj, "X 2");
    changed.symbols.push(UserSymbol { key: "user:y".into(), name: "Y".into(), ..Default::default() });
    commit(&p.fs, &p.copy, &prj, &changed, &mut wc);

    let (_, ours, theirs) = sides(&*p.fs, &prj, p.original.parent(), &c_dir, library::STANDARD).unwrap();
    let plan = plan(&ours, &theirs);
    let x = plan.rows.iter().find(|r| r.key == "user:x").unwrap();
    assert_eq!(x.case, Case::SourceNewer);
    let fields = item_diff(&ours, &theirs, x).unwrap();
    assert!(fields.iter().any(|f| f.path == "name" && f.before == Some(json!("X")) && f.after == Some(json!("X 2"))), "{fields:?}");
    assert!(fields.iter().all(|f| f.before.is_some() && f.after.is_some()), "{fields:?}");
    let y = plan.rows.iter().find(|r| r.key == "user:y").unwrap();
    assert_eq!(y.case, Case::New);
    let fields = item_diff(&ours, &theirs, y).unwrap();
    assert!(fields.iter().any(|f| f.path == "key" && f.after == Some(json!("user:y"))) && fields.iter().all(|f| f.before.is_none()), "{fields:?}");
    // The plan and its diff change nothing.
    assert_eq!(load(&p.fs, &p.original), prj);
}

#[test]
fn a_macro_with_parameters_opens_from_its_folder_and_a_new_and_a_newer_one_are_taken() {
    let (p, prj) = pair("macros");
    let class = |text: &str| -> Macro { serde_json::from_value(json!({"name": "Socket", "description": text, "parameters": [{"name": "outlets"}]})).unwrap() };
    let with = |prj: &Project, text: &str| {
        let mut prj = prj.clone();
        crate::macros::keep(&mut prj, &class(text));
        prj
    };
    let (mut w, mut wc) = (writer(&p.rec, || 1_000), writer(&p.rec, || 2_000));
    let first = with(&prj, "one");
    commit(&p.fs, &p.copy, &prj, &first, &mut wc);
    assert_eq!(load(&p.fs, &p.copy).component_classes, first.component_classes);
    let (answer, taken) = sync_and_save(&p.fs, &p.original, &prj, &p.copy, &[], &mut w);
    assert_eq!(row(&answer, "Socket").unwrap()["case"], "new", "{answer}");
    assert_eq!(taken.component_classes, first.component_classes);
    let copy = load(&p.fs, &p.copy);
    commit(&p.fs, &p.copy, &copy, &with(&copy, "two"), &mut wc);
    let (answer, taken) = sync_and_save(&p.fs, &p.original, &taken, &p.copy, &[], &mut w);
    assert_eq!(row(&answer, "Socket").unwrap()["case"], "source_newer", "{answer}");
    assert_eq!(taken.component_classes[0].description, "two");
}

#[test]
fn a_pinned_item_is_never_taken_nor_removed() {
    let a = || vec![rev("aaaa0000", 1, T1, Some("h1"), &["h0"])];
    let pinned = |mut s: Side| {
        s.pinned.insert(("symbol".into(), "i".into()));
        s
    };
    // Newer in the source, removed in the source: pinned, not taken by default nor by a choice.
    let ours = pinned(side(vec![item("symbol", "K", "i", "h0")], vec![]));
    let theirs = side(vec![item("symbol", "K", "i", "h1")], vec![("i", a())]);
    let p = plan(&ours, &theirs);
    assert_eq!(p.rows[0].case, Case::Pinned);
    assert!(!p.rows[0].by_default && !Case::Pinned.takeable());
    assert!(apply(&with_symbol(), &ours, &theirs, &p, |_| true).unwrap().is_none(), "a choice does not take it");
    let removed = vec![rev("bbbb0000", 1, T1, Some("h1"), &[]), rev("bbbb0000", 2, T2, None, &["h1"])];
    assert_eq!(case(&pinned(side(vec![item("symbol", "K", "i", "h1")], vec![])), &side(vec![], vec![("i", removed)])), Case::Pinned);
    // The same hash stays the same; another item is not pinned.
    assert_eq!(case(&pinned(side(vec![item("symbol", "K", "i", "h1")], vec![])), &side(vec![item("symbol", "K", "i", "h1")], vec![])), Case::Same);
    assert_eq!(case(&pinned(side(vec![item("symbol", "K", "j", "h0")], vec![])), &side(vec![item("symbol", "K", "j", "h1")], vec![("j", a())])), Case::SourceNewer);
}

#[test]
fn a_master_update_reaches_the_project_unless_it_is_pinned_and_a_newer_project_copy_stays() {
    let (p, prj) = pair("master");
    let c_dir = p.copy.parent().unwrap().to_path_buf();
    // The copy is the master library: its symbol changes.
    let mut wc = writer(&p.rec, || 1_000);
    let master = named(&prj, "Master");
    commit(&p.fs, &p.copy, &prj, &master, &mut wc);
    // Pinned at the project's revision: listed, kept, and a `take` of it refused.
    let mut wo = writer(&p.rec, || 2_000);
    let mut pinned = prj.clone();
    pinned.standards.revision_pins.entry("symbol".into()).or_default().insert(hash(&prj, "user:x").id);
    let (answer, kept) = sync_and_save(&p.fs, &p.original, &pinned, &c_dir, &[], &mut wo);
    assert_eq!((row(&answer, "user:x").unwrap()["case"].as_str(), answer["taken"].as_u64()), (Some("pinned"), Some(0)), "{answer}");
    assert_eq!(kept, pinned);
    let refused = sync(&*p.fs, &pinned, p.original.parent(), &c_dir, false, &["symbol:user:x".into()]).unwrap_err();
    assert!(refused.contains("pinned"), "{refused}");
    // Not pinned: the master's change reaches the project on request.
    let (_, taken) = sync_and_save(&p.fs, &p.original, &prj, &c_dir, &[], &mut wo);
    assert_eq!(taken.symbols.iter().find(|s| s.key == "user:x").unwrap().name, "Master");
    // The project changes it after: a sync from the master never overwrites the newer project copy.
    let newer = named(&taken, "Project");
    commit(&p.fs, &p.original, &taken, &newer, &mut wo);
    let (answer, after) = sync_and_save(&p.fs, &p.original, &newer, &c_dir, &[], &mut wo);
    assert_eq!(row(&answer, "user:x").unwrap()["case"], "older_in_source", "{answer}");
    assert_eq!(after, newer);
    assert_eq!(load(&p.fs, &p.original).symbols.iter().find(|s| s.key == "user:x").unwrap().name, "Project");
}

#[test]
fn following_a_master_takes_only_the_items_newer_in_it() {
    let a = |id: &str| (id.to_string(), vec![rev("aaaa0000", 1, T1, Some("h1"), &["h0"])]);
    let theirs = |ids: &[&str]| {
        let mut s = side(ids.iter().map(|id| item("symbol", id, id, "h1")).collect(), vec![]);
        for id in ids {
            let (id, list) = a(id);
            s.history.items.insert(("symbol".into(), id), history::order(list));
        }
        s
    };
    // n newer in the source, p pinned, o newer in the project; m only in the source.
    let mut ours = side(vec![item("symbol", "n", "n", "h0"), item("symbol", "p", "p", "h0"), item("symbol", "o", "o", "h1")], vec![]);
    ours.history.items.insert(("symbol".into(), "o".into()), history::order(vec![rev("bbbb0000", 1, T2, Some("h1"), &["h0"]), rev("bbbb0000", 2, T3, Some("h2"), &["h1"])]));
    ours.items[2].hash = "h2".into();
    ours.pinned.insert(("symbol".into(), "p".into()));
    let p = plan(&ours, &theirs(&["n", "p", "o", "m"]));
    let followed: Vec<(&str, Case, bool)> = p.rows.iter().map(|r| (r.key.as_str(), r.case, r.followed())).collect();
    assert_eq!(followed, vec![("n", Case::SourceNewer, true), ("p", Case::Pinned, false), ("o", Case::OlderInSource, false), ("m", Case::New, false)]);
}

#[test]
fn a_dictionary_that_names_a_placeholder_its_line_lacks_is_not_taken() {
    let (p, prj) = pair("placeholders");
    let with = |line: &str, t: &str| {
        let mut next = prj.clone();
        next.languages.dictionary.insert(line.into(), BTreeMap::from([("de".to_string(), t.to_string())]));
        next
    };
    let c_dir = p.copy.parent().unwrap();
    let mut w = writer(&p.rec, || 1_000);
    commit(&p.fs, &p.copy, &prj, &with("Motor %0", "Motor %1"), &mut w);
    let e = sync(&*p.fs, &prj, p.original.parent(), c_dir, false, &[]).unwrap_err();
    assert!(e.contains("%1"), "{e}");
    commit(&p.fs, &p.copy, &with("Motor %0", "Motor %1"), &with("Motor %0", "Antrieb %0"), &mut w);
    let mut prj = prj;
    prj.languages.add_keep("Motor 4");
    let (_, taken) = sync_and_save(&p.fs, &p.original, &prj, c_dir, &[], &mut w);
    assert_eq!(taken.languages.lookup("Motor 3", "de").as_deref(), Some("Antrieb 3"));
    assert_eq!(taken.languages.lookup("Motor 4", "de").as_deref(), Some("Motor 4"), "the project's own list of texts that are not translated stays");
}

/// #1736: the items of another folder are not read through links that lead out of it.
#[test]
fn a_source_with_an_item_behind_a_link_that_leads_out_of_it_is_refused() {
    let (p, mut prj) = pair("sync-links");
    let (ours, source) = (p.original.parent().unwrap(), p.copy.parent().unwrap());
    let item = library::files(&prj).unwrap().into_keys().find(|rel| rel.contains("/symbol/") && library::is_file(rel)).unwrap();
    let outside = Path::new("/mem/sync-links/outside.json");
    p.fs.rename(&source.join(&item), outside).unwrap();
    p.memory.link(&source.join(&item), outside).unwrap();
    assert!(sync(&*p.fs, &prj, Some(ours), source, true, &[]).is_err_and(|e| e.contains("leads out")));
    prj.standards.masters.insert(crate::model::standards::GENERAL.into(), source.display().to_string());
    assert!(company_items(&*p.fs, &prj, &["symbol"]).is_err_and(|e| e.contains("leads out")));
}

/// A project folder with items in the standards `acme` and `iec` (and the symbol `user:x`), and a copy made by hand.
fn pair_with_standards(name: &str) -> (Pair, Project) {
    let memory = MemoryFs::shared();
    let fs: Fs = memory.clone();
    let original = PathBuf::from(format!("/mem/{name}/original/Plant.oecproj"));
    let copy = PathBuf::from(format!("/mem/{name}/copy/Plant.oecproj"));
    ProjectFolderStore::create_in(&fs, &original, &library::with_standards(with_symbol())).unwrap();
    copy_tree(&fs, &memory, original.parent().unwrap(), copy.parent().unwrap());
    let prj = load(&fs, &original);
    (Pair { memory, fs, rec: Arc::default(), original, copy }, prj)
}

/// `prj` with `text` on the title block `key` of `standard`, made when there is none.
fn block(prj: &Project, standard: &str, key: &str, text: &str) -> Project {
    let mut next = prj.clone();
    let made: crate::model::forms::Form = serde_json::from_value(json!({ "name": key, "items": [{ "type": "Text", "pos": { "x": 1, "y": 2 }, "text": text, "size": 2, "anchor": "Left" }] })).unwrap();
    let blocks = &mut next.standards.libraries.get_mut(standard).unwrap().title_block;
    match blocks.iter_mut().find(|b| b.name == key) {
        Some(b) => *b = made,
        None => blocks.push(made),
    }
    next.follow_library_ids(prj);
    next
}

/// Every row of a sync that differs: its name, its case and whether it is taken by default.
fn cases(plan: &SyncPlan) -> Vec<(String, Case, bool)> {
    plan.rows.iter().filter(|r| r.case != Case::Same).map(|r| (r.name(), r.case, r.by_default)).collect()
}

#[test]
fn a_sync_of_a_standard_takes_its_newer_items_and_leaves_general_and_the_others() {
    let (p, prj) = pair_with_standards("standard-newer");
    let mut w = writer(&p.rec, || 1_000_000);
    // The master changes a block of `acme`, one of `iec` and a symbol of General, and adds a block to `acme`.
    let mut master = block(&block(&block(&prj, "acme", "Client", "New"), "acme", "Extra", "E"), "iec", "Client", "IEC");
    master.symbols.iter_mut().find(|s| s.key == "user:x").unwrap().name = "Newer".into();
    commit(&p.fs, &p.copy, &prj, &master, &mut w);
    let (ours, source) = (p.original.parent(), p.copy.parent().unwrap());
    let out = sync_standard(&*p.fs, &prj, ours, source, "acme", false, &[], &|_, _| Vec::new()).unwrap();
    let names: Vec<&str> = out.answer["items"].as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["acme:title_block:Client", "acme:title_block:Extra"], "{}", out.answer);
    let (next, notes) = out.taken.unwrap();
    assert_eq!(notes.len(), 2);
    assert_eq!(next.standards.libraries["acme"].title_block.iter().map(|b| (b.name.as_str(), b.items.len())).collect::<Vec<_>>(), [("Client", 1), ("Cover", 0), ("Extra", 1)]);
    assert_eq!(next.standards.ids["acme"]["title_block"]["Client"], prj.standards.ids["acme"]["title_block"]["Client"]);
    assert_eq!(next.standards.ids["acme"]["title_block"]["Extra"], master.standards.ids["acme"]["title_block"]["Extra"]);
    // Nothing else changed: the other standard, General, the list and the pins.
    let mut rest = next.clone();
    rest.standards.libraries.insert("acme".into(), prj.standards.libraries["acme"].clone());
    rest.standards.ids = prj.standards.ids.clone();
    assert!(rest == prj);
    // Saved, the take is in the history of the item, and nothing is left to take.
    w.note_sync(notes);
    w.command = "sync_library".into();
    commit(&p.fs, &p.original, &prj, &next, &mut w);
    let (_, ours_side, theirs) = sides(&*p.fs, &next, ours, source, "acme").unwrap();
    assert!(cases(&plan(&ours_side, &theirs)).is_empty());
    // General's sync answers as before: its own symbol alone, without a standard in its rows.
    let general = sync(&*p.fs, &next, ours, source, true, &[]).unwrap().answer;
    assert_eq!(general["items"].as_array().unwrap().len(), 1, "{general}");
    let symbol = row(&general, "user:x").unwrap();
    assert_eq!((&symbol["name"], symbol.get("standard"), symbol.get("moves")), (&json!("symbol:user:x"), None, None));
}

#[test]
fn a_newer_project_copy_and_a_pinned_item_of_a_standard_stay() {
    let (p, prj) = pair_with_standards("standard-kept");
    let mut w = writer(&p.rec, || 1_000_000);
    commit(&p.fs, &p.copy, &prj, &block(&prj, "acme", "Cover", "Master"), &mut w);
    // The project changes `Client` after the master, and pins `Cover`.
    let mut changed = block(&prj, "acme", "Client", "Project");
    changed.standards.revision_pins.entry("title_block".into()).or_default().insert(prj.standards.ids["acme"]["title_block"]["Cover"].clone());
    let mut own = writer(&p.rec, || 2_000_000);
    commit(&p.fs, &p.original, &prj, &changed, &mut own);
    let (ours, source) = (p.original.parent(), p.copy.parent().unwrap());
    let (_, ours_side, theirs) = sides(&*p.fs, &changed, ours, source, "acme").unwrap();
    assert_eq!(cases(&plan(&ours_side, &theirs)), [("acme:title_block:Client".to_string(), Case::OlderInSource, false), ("acme:title_block:Cover".to_string(), Case::Pinned, false)]);
    let out = sync_standard(&*p.fs, &changed, ours, source, "acme", false, &[], &|_, _| Vec::new()).unwrap();
    assert!(out.taken.is_none(), "{}", out.answer);
    let refused = sync_standard(&*p.fs, &changed, ours, source, "acme", false, &["acme:title_block:Cover".into()], &|_, _| Vec::new()).unwrap_err();
    assert!(refused.contains("acme:title_block:Cover"), "{refused}");
}

#[test]
fn a_new_item_that_wins_a_used_key_is_taken_only_when_named() {
    let (p, prj) = pair_with_standards("standard-wins");
    let mut w = writer(&p.rec, || 1_000_000);
    commit(&p.fs, &p.copy, &prj, &block(&block(&prj, "acme", "Used", "U"), "acme", "Free", "F"), &mut w);
    let (ours, source) = (p.original.parent(), p.copy.parent().unwrap());
    // `Used` is a block of General that page 2 names.
    let uses = |before: &Project, after: &Project| {
        let has = |prj: &Project| prj.standards.libraries["acme"].title_block.iter().any(|b| b.name == "Used");
        let moved = Moved { kind: "title_block".into(), key: "Used".into(), from: Some("general".into()), to: Some("acme".into()), used_by: vec!["2".into()] };
        if !has(before) && has(after) { vec![moved] } else { Vec::new() }
    };
    let out = sync_standard(&*p.fs, &prj, ours, source, "acme", false, &[], &uses).unwrap();
    assert_eq!((&row(&out.answer, "Used").unwrap()["taken"], &row(&out.answer, "Free").unwrap()["taken"]), (&json!(false), &json!(true)));
    assert_eq!(row(&out.answer, "Used").unwrap()["moves"], json!({ "from": "general", "to": "acme", "used_by": ["2"] }));
    let named = sync_standard(&*p.fs, &prj, ours, source, "acme", false, &["acme:title_block:Used".into()], &uses).unwrap();
    assert_eq!(named.taken.unwrap().0.standards.libraries["acme"].title_block.len(), 4);
}

#[test]
fn an_item_changed_on_both_sides_and_renamed_in_the_source_names_the_pages_it_moves() {
    let (p, prj) = pair_with_standards("standard-renamed");
    let changed = block(&prj, "acme", "Client", "Project");
    commit(&p.fs, &p.original, &prj, &changed, &mut writer(&p.rec, || 1_000_000));
    // The master changes the block later and renames it.
    let mut master = block(&prj, "acme", "Client", "Master");
    master.standards.libraries.get_mut("acme").unwrap().title_block.iter_mut().find(|b| b.name == "Client").unwrap().name = "Customer".into();
    let ids = master.standards.ids.get_mut("acme").unwrap().get_mut("title_block").unwrap();
    let id = ids.remove("Client").unwrap();
    ids.insert("Customer".into(), id);
    commit(&p.fs, &p.copy, &prj, &master, &mut writer(&p.rec, || 2_000_000));
    let (_, ours, theirs) = sides(&*p.fs, &changed, p.original.parent(), p.copy.parent().unwrap(), "acme").unwrap();
    let mut plan = plan(&ours, &theirs);
    let uses = |_: &Project, after: &Project| {
        let gone = !after.standards.libraries["acme"].title_block.iter().any(|b| b.name == "Client");
        let moved = Moved { kind: "title_block".into(), key: "Client".into(), from: Some("acme".into()), to: Some("iec".into()), used_by: vec!["2".into()] };
        if gone { vec![moved] } else { Vec::new() }
    };
    ask_for_used(&changed, &ours, &theirs, &mut plan, &uses);
    let row = plan.rows.iter().find(|r| r.key == "Customer").unwrap();
    assert_eq!((row.case, row.proposed, row.by_default), (Case::BothChanged, Some("source"), false));
    assert_eq!(row.moves.as_ref().map(|m| m.used_by.clone()), Some(vec!["2".to_string()]));
}

#[test]
fn a_source_without_items_of_the_standard_is_named() {
    let (p, prj) = pair("standard-none");
    let e = sides(&*p.fs, &prj, p.original.parent(), p.copy.parent().unwrap(), "acme").unwrap_err();
    assert!(e.contains("acme"), "{e}");
}

/// A master of an older version holds the symbol of a DXF block by its older key (#2156).
#[test]
fn a_dxf_symbol_of_an_older_master_is_taken_by_its_key_of_today_once() {
    let mut master = demo_project();
    master.symbols.push(UserSymbol { key: "dxf_demo".into(), name: "DEMO".into(), ..Default::default() });
    let memory = MemoryFs::new();
    let fs: Fs = Arc::new(memory);
    let (from, to) = (PathBuf::from("/m/m.oecproj"), PathBuf::from("/p/p.oecproj"));
    ProjectFolderStore::create_in(&fs, &from, &master).unwrap();
    ProjectFolderStore::create_in(&fs, &to, &demo_project()).unwrap();
    let rec = Arc::new(Mutex::new(Computer::default()));
    let mut w = writer(&rec, || 1_000);
    let prj = load(&fs, &to);
    let (_, next) = sync_and_save(&fs, &to, &prj, Path::new("/m"), &[], &mut w);
    for prj in [next, load(&fs, &to)] {
        let keys: Vec<&str> = prj.symbols.iter().filter(|u| u.name == "DEMO").map(|u| u.key.as_str()).collect();
        assert_eq!(keys, ["user:dxf:demo"]);
        assert_eq!(prj.library_id("symbol", "user:dxf:demo"), Project::derived_library_id("symbol", "dxf_demo"));
        assert!(!prj.library_ids.get("symbol").is_some_and(|ids| ids.contains_key("dxf_demo")));
        // Nothing to take again.
        let again = sync(&*fs, &prj, to.parent(), Path::new("/m"), true, &[]).unwrap().answer;
        assert_eq!(again["taken"], 0, "{again}");
    }
}

#[test]
fn a_symbol_retired_in_the_master_is_retired_in_the_project_that_places_it() {
    let (p, prj) = pair("retired");
    let c_dir = p.copy.parent().unwrap().to_path_buf();
    let mut wo = writer(&p.rec, || 2_000);
    let mut placed = prj.clone();
    let id = placed.new_id();
    placed.pages[0].symbols.push(crate::model::SymbolInst { id, sym: "user:x".into(), tag: "-A99".into(), ..Default::default() });
    commit(&p.fs, &p.original, &prj, &placed, &mut wo);
    let placed = load(&p.fs, &p.original);
    let mut master = prj.clone();
    master.symbols.iter_mut().find(|s| s.key == "user:x").unwrap().retired = true;
    commit(&p.fs, &p.copy, &prj, &master, &mut writer(&p.rec, || 1_000));
    let (_, taken) = sync_and_save(&p.fs, &p.original, &placed, &c_dir, &[], &mut wo);
    assert_eq!(crate::symlib::retired_keys(&taken), ["user:x"].into());
    assert_eq!(taken.pages, placed.pages, "what is placed stays");
    let saved = load(&p.fs, &p.original);
    assert!(saved.symbol("user:x").is_some() && crate::symlib::retired_keys(&saved).contains("user:x"));
}

#[test]
fn a_read_of_a_source_nobody_wants_any_more_ends_before_its_next_file() {
    let (p, prj) = pair("cancelled");
    let mut wc = writer(&p.rec, || 1_000);
    commit(&p.fs, &p.copy, &prj, &named(&prj, "X 2"), &mut wc);
    let dir = p.copy.parent().unwrap();
    let asked = std::cell::Cell::new(0);
    let until = |last: usize| {
        asked.set(0);
        let read = source_side(&*p.fs, dir, library::STANDARD, &|| {
            asked.set(asked.get() + 1);
            asked.get() >= last
        });
        read.map(|_| asked.get())
    };
    let all = until(usize::MAX).unwrap();
    assert!(all > 3, "{all}");
    // Also in the history, which is read last: a part of it is no result.
    for last in 1..=all {
        assert_eq!(until(last), Err(String::new()), "{last} of {all}");
    }
}

#[test]
fn a_changed_further_page_of_a_macro_is_one_field_of_its_diff() {
    let page = json!([{"clip": {"texts": [{"id": 1, "text": "a"}]}}]);
    let m: Macro = serde_json::from_value(json!({"name": "M", "kind": "Pages", "pages": page, "variants": [{"name": "B", "pages": page}]})).unwrap();
    let mut n = m.clone();
    n.clips_mut().flat_map(|c| &mut c.texts).for_each(|t| t.text = "b".into());
    let paths: Vec<String> = macro_diff(&m, &n).into_iter().map(|f| f.path).collect();
    assert_eq!(paths, ["pages[0].clip", "variants[0].pages[0].clip"]);
}
