use super::*;
use crate::testing::{session, temp_dir};
use openecraft_core::engine::object::{PropRef, Value};
use openecraft_core::engine::journal::Line;
use openecraft_core::engine::{ClientId, Origin, TypedOp, PROJECT};
use openecraft_core::model::Project;
use openecraft_core::store::ProjectFolder;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;

type Editor = openecraft_session::session::Session;

/// The project folder of the demo project in `dir`/plant and its manifest.
fn demo_folder(dir: &Path) -> PathBuf {
    ProjectFolder::create(&dir.join("plant"), &openecraft_core::sample::demo_project()).unwrap();
    std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap()
}

/// An MCP server's session that opened the folder of `manifest`, its folds left to the test.
fn mcp_on(manifest: &Path) -> Session {
    let mut s = session();
    s.hosts = true;
    s.origin = Origin::Mcp;
    s.set_fold_times(Duration::from_secs(3600), Duration::from_secs(3600));
    s.open(manifest.to_str().unwrap()).unwrap();
    s
}

/// An editor that opened the folder of `manifest`, its folds left to the test.
fn editor_on(manifest: &Path) -> Editor {
    let mut editor = Editor::new(Project::default(), None);
    editor.replace(ProjectFolder::open(manifest).unwrap().load().unwrap().project, Some(manifest.display().to_string()), None);
    let long = Duration::from_secs(3600);
    editor.set_fold_times(openecraft_session::session::FoldTimes { idle: long, longest: long });
    editor
}

/// A step of the agent (`describe`) that the editor shows: it follows the host and has read the
/// files after the host's fold, since the host's steps come after that read.
fn follow_first(s: &mut Session, editor: &mut Editor) {
    s.edit_typed("describe", |prj| {
        let mut next = prj.clone();
        next.info.description = "Followed".into();
        Ok((next, ()))
    })
    .unwrap();
    s.commit();
    s.host_refused().unwrap();
    serve_until(s, editor, |_, e| e.prj.info.description == "Followed");
}

fn stored(manifest: &Path) -> Project {
    ProjectFolder::open(manifest).unwrap().load().unwrap().project
}

/// Renames the project as a tool does: one typed step, then the commit that journals it.
fn rename_in_run(s: &mut Session, name: &str) -> Result<(), String> {
    s.edit_typed("rename", |prj| {
        let mut next = prj.clone();
        next.info.name = name.into();
        Ok((next, ()))
    })?;
    s.commit();
    s.host_refused()
}

/// Serves both programs in turn, as each would between its own work, until `done` holds (at most 30 s).
fn serve_until(s: &mut Session, editor: &mut Editor, done: impl Fn(&Session, &Editor) -> bool) {
    let start = Instant::now();
    while !done(s, editor) {
        assert!(start.elapsed() < Duration::from_secs(30), "waited in vain: {:?} / {:?}", s.project().map(|p| (p.info.name.clone(), p.pages[0].name.clone())), (editor.prj.info.name.clone(), editor.prj.pages[0].name.clone(), editor.dirty()));
        s.serve_clients();
        // A frame of the editor commits what was done in it (an undo).
        editor.commit(true);
        editor.serve_clients(true);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Serves the editor alone until it hosts the folder (at most 30 s).
fn until_host(editor: &mut Editor) {
    let start = Instant::now();
    while !editor.is_host() {
        assert!(start.elapsed() < Duration::from_secs(30), "the guest never took over");
        editor.serve_clients(true);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The lines of the journal and the history of the folder `plant`, by their numbers.
fn all_lines(plant: &Path) -> Vec<openecraft_core::engine::journal::Line> {
    let segments = journal::segments(&Native, plant).unwrap();
    let history = openecraft_core::store::journal_history::read(&Native, plant);
    let mut lines: Vec<_> = segments.segments.iter().flat_map(|s| s.lines.clone()).chain(history.iter().flat_map(|s| s.lines.clone())).collect();
    lines.sort_by_key(|l| l.seq);
    lines
}

fn rename_page(prj: &Project, name: &str) -> Txn {
    let page = &prj.pages[0];
    let op = TypedOp::SetProp { object: page.id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(page.name.clone()), after: Value::Text(name.into()) };
    Txn::new(ClientId(1), Origin::Cli, "rename_page", 0, vec![Op::Typed(op)])
}

#[test]
fn an_mcp_server_hosts_a_folder_no_program_has_open_and_a_command_line_run_does_not() {
    let dir = temp_dir("hosting-who");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let mut run = session();
    run.open(file.to_str().unwrap()).unwrap();
    assert!(!run.is_host() && !local::is_hosted(&Native, &plant), "a one-shot run writes the folder alone");
    drop(run);
    let mut s = mcp_on(&file);
    assert!(s.is_host() && local::is_hosted(&Native, &plant));
    let name = stored(&file).info.name;
    rename_in_run(&mut s, "Journaled").unwrap();
    assert!(!s.unsaved(), "a step in the journal is safe");
    assert_eq!(stored(&file).info.name, name, "the files wait for a fold");
    assert_eq!(all_lines(&plant).iter().map(|l| l.command.as_str()).collect::<Vec<_>>(), ["rename"]);
    // A fold is due after the idle time.
    s.set_fold_times(Duration::ZERO, Duration::ZERO);
    assert!(s.between_calls().is_empty());
    assert_eq!(stored(&file).info.name, "Journaled");
    assert!(journal::segments(&Native, &plant).unwrap().segments.is_empty(), "the folded lines are in the history");
    rename_in_run(&mut s, "At the end").unwrap();
    drop(s);
    assert_eq!(stored(&file).info.name, "At the end", "folded when the run ends");
    assert!(!local::is_hosted(&Native, &plant));
}

#[test]
fn an_mcp_host_and_an_editor_guest_land_each_edit_once_in_order_and_undo_their_own() {
    let dir = temp_dir("hosting-guest");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let mut s = mcp_on(&file);
    let mut editor = editor_on(&file);
    assert!(s.is_host() && editor.follows_host());
    // The editor edits at once, before it has read the files after the host's fold.
    let (name, page) = (s.project().unwrap().info.name.clone(), s.project().unwrap().pages[0].name.clone());
    editor.edit(Origin::Editor, "rename_page", |p| p.pages[0].name = "From the editor".into());
    serve_until(&mut s, &mut editor, |s, e| s.project().unwrap().pages[0].name == "From the editor" && !e.dirty());
    rename_in_run(&mut s, "From the agent").unwrap();
    serve_until(&mut s, &mut editor, |_, e| e.prj.info.name == "From the agent");
    // Each side takes back its own step.
    assert!(s.undo().unwrap());
    serve_until(&mut s, &mut editor, |_, e| e.prj.info.name == name);
    assert_eq!(editor.prj.pages[0].name, "From the editor", "the agent's undo leaves the editor's step");
    editor.undo();
    serve_until(&mut s, &mut editor, |s, e| s.project().unwrap().pages[0].name == page && !e.dirty());
    assert_eq!(s.project().unwrap().info.name, name);
    s.fold_now().unwrap();
    // One journal, every step once, in the order they were made.
    let lines = all_lines(&plant);
    let commands: Vec<(&str, Origin)> = lines.iter().map(|l| (l.command.as_str(), l.front_end)).collect();
    assert_eq!(commands.len(), 4, "{commands:?}");
    assert_eq!(&commands[..2], [("rename_page", Origin::Editor), ("rename", Origin::Mcp)]);
    assert_eq!((commands[2].0, commands[3].0), ("undo", "undo"));
    assert!(lines.iter().all(|l| l.session == lines[0].session), "only the host journals");
    let files = stored(&file);
    assert_eq!((files.info.name.as_str(), files.pages[0].name.as_str()), (name.as_str(), page.as_str()));
}

#[test]
fn the_guest_takes_over_when_the_mcp_host_ends() {
    let dir = temp_dir("hosting-ends");
    let file = demo_folder(&dir);
    let mut s = mcp_on(&file);
    let mut editor = editor_on(&file);
    rename_in_run(&mut s, "Before the end").unwrap();
    serve_until(&mut s, &mut editor, |_, e| e.prj.info.name == "Before the end");
    drop(s);
    assert_eq!(stored(&file).info.name, "Before the end", "the host folds when it ends");
    until_host(&mut editor);
    editor.edit(Origin::Editor, "rename", |p| p.info.name = "After the end".into());
    editor.fold_now();
    assert_eq!(stored(&file).info.name, "After the end");
}

#[test]
fn the_mcp_host_killed_loses_nothing_to_the_guest_that_takes_over() {
    let dir = temp_dir("hosting-killed");
    let file = demo_folder(&dir);
    let mut s = mcp_on(&file);
    let mut editor = editor_on(&file);
    editor.edit(Origin::Editor, "rename_page", |p| p.pages[1].name = "From the editor".into());
    serve_until(&mut s, &mut editor, |s, e| s.project().unwrap().pages[1].name == "From the editor" && !e.dirty());
    // The agent's last step is in the journal only: the host is killed before any fold.
    rename_in_run(&mut s, "Before the kill").unwrap();
    s.kill_host();
    drop(s);
    until_host(&mut editor);
    assert_eq!((editor.prj.info.name.as_str(), editor.prj.pages[1].name.as_str()), ("Before the kill", "From the editor"));
    editor.fold_now();
    let files = stored(&file);
    assert_eq!((files.info.name.as_str(), files.pages[1].name.as_str()), ("Before the kill", "From the editor"), "nothing lost");
}

#[test]
fn a_second_mcp_run_joins_the_mcp_host_and_hosts_once_it_ends() {
    let dir = temp_dir("hosting-second");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let mut s = mcp_on(&file);
    let (said, heard) = channel::<()>();
    let (go, wait) = channel::<()>();
    let manifest = file.clone();
    let second = std::thread::spawn(move || {
        let mut b = mcp_on(&manifest);
        assert!(!b.is_host(), "the folder has a host");
        rename_in_run(&mut b, "From the second run").unwrap();
        assert!(!b.unsaved(), "the host took the step");
        said.send(()).unwrap();
        // The first run ended: this one hosts the folder from its next step on.
        wait.recv().unwrap();
        rename_in_run(&mut b, "Alone").unwrap();
        assert!(b.is_host());
        said.send(()).unwrap();
        wait.recv().unwrap();
    });
    while heard.try_recv().is_err() {
        s.serve_clients();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(s.project().unwrap().info.name, "From the second run");
    drop(s);
    go.send(()).unwrap();
    heard.recv().unwrap();
    assert!(local::is_hosted(&Native, &plant));
    go.send(()).unwrap();
    second.join().unwrap();
    assert_eq!(stored(&file).info.name, "Alone");
    let commands: Vec<String> = all_lines(&plant).into_iter().map(|l| l.command).collect();
    assert_eq!(commands, ["rename", "rename"], "each step once");
}

#[test]
fn a_request_during_a_tool_call_is_answered_after_it() {
    let dir = temp_dir("hosting-busy");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let woke = Arc::new(AtomicBool::new(false));
    let mut s = session();
    s.hosts = true;
    s.set_fold_times(Duration::from_secs(3600), Duration::from_secs(3600));
    s.set_wake(Arc::new({
        let woke = Arc::clone(&woke);
        move || woke.store(true, Ordering::SeqCst)
    }));
    s.open(file.to_str().unwrap()).unwrap();
    let txn = rename_page(s.project().unwrap(), "From the other program");
    let (said, heard) = channel();
    let asking = std::thread::spawn({
        let plant = plant.clone();
        move || {
            let Ok(local::Join::Joined(client)) = local::Client::join(&Native, &plant) else { panic!("joins the host") };
            said.send(client.apply(&txn)).unwrap();
        }
    });
    let start = Instant::now();
    while !woke.load(Ordering::SeqCst) {
        assert!(start.elapsed() < Duration::from_secs(30), "the request never came");
        std::thread::sleep(Duration::from_millis(5));
    }
    // The tool call that runs while the request waits.
    rename_in_run(&mut s, "From the tool").unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert!(heard.try_recv().is_err(), "not answered during the call");
    let start = Instant::now();
    let answer = loop {
        assert!(start.elapsed() < Duration::from_secs(30), "never answered");
        s.serve_clients();
        if let Ok(answer) = heard.try_recv() {
            break answer;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    asking.join().unwrap();
    let seq = answer.unwrap();
    let prj = s.project().unwrap();
    assert_eq!((prj.info.name.as_str(), prj.pages[0].name.as_str()), ("From the tool", "From the other program"));
    let lines = all_lines(&plant);
    assert_eq!(lines.iter().map(|l| (l.command.as_str(), l.seq)).collect::<Vec<_>>(), [("rename", seq - 1), ("rename_page", seq)], "after the call's own step");
}

/// The input of an MCP server: the lines sent, until the sender goes.
struct Input(std::sync::mpsc::Receiver<String>, Vec<u8>);

impl std::io::Read for Input {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.1.is_empty() {
            match self.0.recv() {
                Ok(line) => self.1 = format!("{line}\n").into_bytes(),
                Err(_) => return Ok(0),
            }
        }
        let n = buf.len().min(self.1.len());
        buf[..n].copy_from_slice(&self.1[..n]);
        self.1.drain(..n);
        Ok(n)
    }
}

/// The output of an MCP server, read by the test.
#[derive(Clone, Default)]
struct Output(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Output {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Output {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }

    /// Waits for `n` answers (at most 60 s).
    fn wait_for(&self, n: usize) {
        let start = Instant::now();
        while self.text().lines().count() < n {
            assert!(start.elapsed() < Duration::from_secs(60), "no answer: {}", self.text());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn call(id: u64, tool: &str, arguments: serde_json::Value) -> String {
    serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": tool, "arguments": arguments } }).to_string()
}

#[test]
fn the_pre_commit_fold_reaches_an_mcp_server_waiting_for_its_agent() {
    let dir = temp_dir("hosting-hook");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let (lines, input) = channel::<String>();
    let output = Output::default();
    let server = std::thread::spawn({
        let output = output.clone();
        move || {
            let mut s = session();
            s.set_fold_times(Duration::from_secs(3600), Duration::from_secs(3600));
            crate::mcp::serve(&mut s, std::io::BufReader::new(Input(input, Vec::new())), output).unwrap();
        }
    });
    lines.send(call(1, "open_project", serde_json::json!({ "path": file.to_str().unwrap() }))).unwrap();
    lines.send(call(2, "set_project_info", serde_json::json!({ "name": "By the agent" }))).unwrap();
    output.wait_for(2);
    assert!(local::is_hosted(&Native, &plant), "{}", output.text());
    assert_ne!(stored(&file).info.name, "By the agent", "the files wait for a fold");
    // The hook of git runs while the agent thinks: the server folds between its calls.
    let seq = local::fold_before_commit(&Native, &plant).unwrap();
    assert!(seq >= 1);
    assert_eq!(stored(&file).info.name, "By the agent");
    // The server's own fold_journal folds itself instead of asking its own listener.
    lines.send(call(3, "fold_journal", serde_json::json!({ "path": plant.to_str().unwrap() }))).unwrap();
    output.wait_for(3);
    let last: serde_json::Value = serde_json::from_str(output.text().lines().last().unwrap()).unwrap();
    assert_eq!(last["result"]["isError"], false, "{last}");
    drop(lines);
    server.join().unwrap();
    assert!(!local::is_hosted(&Native, &plant), "let go when the input ends");
}

/// An editor holds its changes back until the merge that waits in the files has its commit: the hook lets that one go.
#[test]
fn the_pre_commit_fold_lets_the_commit_of_a_merge_go_while_the_editor_holds_its_changes() {
    if !openecraft_git::installed() {
        return;
    }
    let dir = temp_dir("hosting-merge");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let commit = ["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=no-hooks", "commit", "-q", "-m", "first"];
    for args in [&["init", "-q"][..], &["add", "-A"], &commit] {
        openecraft_git::git(&plant, args, None).unwrap();
    }
    let mut editor = editor_on(&file);
    until_host(&mut editor);
    let head = plant.join(".git/MERGE_HEAD");
    std::fs::write(&head, openecraft_git::commit_of(&plant, "HEAD").unwrap() + "\n").unwrap();
    editor.hold_for_merge().unwrap().wait_until_gone(head.clone());
    let rename = |prj: &Project| {
        let mut next = prj.clone();
        next.info.name = "Meanwhile".into();
        Ok(openecraft_core::engine::diff(prj, &next))
    };
    editor.edit_typed(Origin::Editor, "rename", rename).unwrap();
    editor.commit(true);
    // The journal writes beside the editor.
    let start = Instant::now();
    while all_lines(&plant).is_empty() {
        assert!(start.elapsed() < Duration::from_secs(30), "no line in the journal");
        editor.serve_clients(true);
        std::thread::sleep(Duration::from_millis(5));
    }
    let hook = std::thread::spawn({
        let path = plant.to_str().unwrap().to_string();
        move || crate::testing::run(&mut session(), "fold_journal", serde_json::json!({ "path": path }))
    });
    while !hook.is_finished() {
        editor.serve_clients(true);
        std::thread::sleep(Duration::from_millis(5));
    }
    let out = hook.join().unwrap().unwrap();
    assert!(out["waiting"].is_string(), "{out}");
    assert_ne!(stored(&file).info.name, "Meanwhile", "held back");
    // The commit ends the merge.
    std::fs::remove_file(&head).unwrap();
    editor.serve_clients(true);
    editor.fold_now();
    assert_eq!(stored(&file).info.name, "Meanwhile");
}

#[test]
fn a_change_to_a_file_another_program_left_unreadable_waits_in_the_journal() {
    let dir = temp_dir("hosting-unreadable");
    let file = demo_folder(&dir);
    let index = dir.join("plant").join("project.json");
    let whole = std::fs::read_to_string(&index).unwrap();
    let mut s = mcp_on(&file);
    s.fold_now().unwrap();
    // A merge of git left its marks in the index, then the host is killed.
    let broken = format!("<<<<<<< ours\n{whole}");
    std::fs::write(&index, &broken).unwrap();
    rename_in_run(&mut s, "Ours").unwrap();
    assert!(s.fold_now().is_err() && s.fold_due_in().is_some(), "the files lack the change");
    assert_eq!(std::fs::read_to_string(&index).unwrap(), broken, "their file is kept");
    s.kill_host();
    std::fs::write(&index, &whole).unwrap();
    let mut next = mcp_on(&file);
    assert_eq!(next.project().unwrap().info.name, "Ours", "replayed from the journal");
    next.fold_now().unwrap();
    assert_eq!(stored(&file).info.name, "Ours");
    // A page that cannot be read, repaired while the server runs.
    let id = next.project().unwrap().pages[0].id;
    let page = dir.join("plant").join("pages").join(format!("{id}.json"));
    let whole = std::fs::read(&page).unwrap();
    std::fs::write(&page, b"{ half").unwrap();
    next.edit("rename_page", |p| p.pages[0].name = "Kept".into()).unwrap();
    next.commit();
    _ = next.fold_now();
    assert_eq!(std::fs::read(&page).unwrap(), b"{ half", "their file is kept");
    next.kill_host();
    std::fs::write(&page, &whole).unwrap();
    let mut last = mcp_on(&file);
    assert_eq!(last.project().unwrap().pages[0].name, "Kept");
    last.fold_now().unwrap();
    assert_eq!(stored(&file).pages[0].name, "Kept");
}

#[test]
fn a_file_another_program_changed_is_kept_and_the_project_read_again_with_it() {
    let dir = temp_dir("hosting-foreign");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let mut s = mcp_on(&file);
    // Another program rewrites the file of the index under the host (a hand edit, a checkout of git).
    let index = plant.join("project.json");
    let theirs = std::fs::read_to_string(&index).unwrap().replacen("\"description\": \"", "\"description\": \"Theirs ", 1);
    std::fs::write(&index, &theirs).unwrap();
    rename_in_run(&mut s, "Ours").unwrap();
    assert!(s.fold_now().is_ok());
    let warnings = s.take_warnings();
    assert!(warnings.iter().any(|w| w.contains("Another program changed files of the project")), "{warnings:?}");
    assert!(s.is_host() && !s.unsaved() && s.fold_due_in().is_none());
    let files = stored(&file);
    assert_eq!((files.info.name.as_str(), s.project().unwrap().info == files.info), ("Ours", true));
    assert!(files.info.description.starts_with("Theirs "), "both changes are in the file");
    assert!(s.take_warnings().is_empty());
    // Both changed one value: theirs stays, and the user hears of it.
    let theirs = std::fs::read_to_string(&index).unwrap().replacen("\"name\": \"Ours\"", "\"name\": \"Their name\"", 1);
    std::fs::write(&index, &theirs).unwrap();
    rename_in_run(&mut s, "Our name").unwrap();
    s.fold_now().unwrap();
    assert_eq!((stored(&file).info.name.as_str(), s.project().unwrap().info.name.as_str()), ("Their name", "Their name"));
    assert!(s.take_warnings().iter().any(|w| w.contains("1 changes made here were left out")));
    assert_eq!(s.replay_conflicts().len(), 1, "`take_replayed` can take it");
    // A read of changed files without a conflict leaves it to be decided.
    let theirs = std::fs::read_to_string(&index).unwrap().replacen("\"description\": \"Theirs ", "\"description\": \"Theirs too ", 1);
    std::fs::write(&index, &theirs).unwrap();
    s.edit_typed("company", |prj| {
        let mut next = prj.clone();
        next.info.company = "Ours".into();
        Ok((next, ()))
    })
    .unwrap();
    s.commit();
    s.fold_now().unwrap();
    assert!(s.take_warnings().iter().all(|w| !w.contains("left out")));
    assert!(stored(&file).info.description.starts_with("Theirs too "));
    assert!(openecraft_session::conflicts::take_ops(s.project().unwrap(), s.replay_conflicts(), &[0]).is_ok_and(|ops| ops.len() == 1));
    // The next step reaches the files.
    rename_in_run(&mut s, "Ours again").unwrap();
    s.fold_now().unwrap();
    assert!(s.take_warnings().is_empty());
    let files = stored(&file);
    assert_eq!(files.info.name, "Ours again");
    assert!(files.info.description.starts_with("Theirs "));
    // The server ends right after such a change: both are in the file it leaves.
    let theirs = std::fs::read_to_string(&index).unwrap().replacen("\"description\": \"Theirs ", "\"description\": \"Last of theirs ", 1);
    std::fs::write(&index, &theirs).unwrap();
    rename_in_run(&mut s, "Last of ours").unwrap();
    s.close_folder();
    let info = stored(&file).info;
    assert_eq!((info.name.as_str(), info.description.starts_with("Last of theirs ")), ("Last of ours", true));
}

#[test]
fn a_change_of_whole_fields_is_made_again_with_its_values() {
    let before = openecraft_core::sample::demo_project();
    let page = before.pages.iter().position(|pg| !pg.symbols.is_empty()).unwrap();
    // Two symbols with one id cannot be told apart: the pages are set whole.
    let mut after = before.clone();
    let twin = after.pages[page].symbols[0].clone();
    after.pages[page].symbols.push(twin);
    let ops = engine::diff(&before, &after);
    assert!(ops.iter().any(TypedOp::is_whole_objects));
    let mut theirs = before.clone();
    theirs.info.name = "Theirs".into();
    let (theirs, report) = replay::redo(&theirs, &before, &after, 1);
    assert_eq!((report.lost, report.conflicts.len()), (0, 0));
    assert_eq!((theirs.info.name.as_str(), theirs.pages[page].symbols.len()), ("Theirs", after.pages[page].symbols.len()));
    // The other program changed the pages too: left out, and counted for the warning.
    let mut theirs = before.clone();
    theirs.pages[page].name = "Theirs".into();
    let report = replay::redo(&theirs, &before, &after, 1).1;
    assert_eq!((report.lost, report.conflicts.len()), (0, 1));
}

#[test]
fn files_of_another_program_leave_the_consent_to_the_newest_format() {
    let dir = temp_dir("hosting-foreign-raise");
    let file = demo_folder(&dir);
    let mut s = mcp_on(&file);
    s.raise = Some(crate::session::Upgrade::Agreed);
    let index = dir.join("plant").join("project.json");
    let theirs = std::fs::read_to_string(&index).unwrap().replacen("\"description\": \"", "\"description\": \"Theirs ", 1);
    std::fs::write(&index, &theirs).unwrap();
    rename_in_run(&mut s, "Ours").unwrap();
    s.fold_now().unwrap();
    assert!(s.project().unwrap().info.description.starts_with("Theirs "), "read again");
    assert!(s.raise == Some(crate::session::Upgrade::Agreed));
}

#[test]
fn a_folder_another_program_has_open_is_not_converted_in_place() {
    let file = demo_folder(&temp_dir("hosting-convert"));
    let mut other = mcp_on(&file);
    let mut s = crate::testing::session();
    let args = serde_json::json!({ "path": file.display().to_string() });
    let before = std::fs::read(&file).unwrap();
    let refused = crate::testing::run(&mut s, "convert_project", args.clone()).unwrap_err();
    assert!(refused.contains("is open in another program"), "{refused}");
    assert_eq!(std::fs::read(&file).unwrap(), before);
    // Its own host and a run after it convert it.
    crate::testing::run(&mut other, "convert_project", args.clone()).unwrap();
    other.close_folder();
    crate::testing::run(&mut s, "convert_project", args).unwrap();
}

#[test]
fn a_save_onto_a_folder_another_program_has_open_is_refused() {
    let file = demo_folder(&temp_dir("hosting-save-onto"));
    let theirs = demo_folder(&temp_dir("hosting-save-onto-other"));
    let mut s = mcp_on(&file);
    let mut other = mcp_on(&theirs);
    rename_in_run(&mut s, "Ours").unwrap();
    let name = stored(&theirs).info.name;
    let refused = s.save(Some(theirs.to_str().unwrap())).unwrap_err();
    assert!(refused.contains("is open in another program"), "{refused}");
    assert_eq!(stored(&theirs).info.name, name, "nothing written beside its host");
    assert!(s.is_host() && s.hosts_path(&file), "the server keeps its folder");
    // Its own folder is saved as before, and the other one once it is let go.
    s.save(Some(file.to_str().unwrap())).unwrap();
    assert_eq!(stored(&file).info.name, "Ours");
    other.close_folder();
    // An agent writes over no other project; a person at the command line does.
    assert!(s.save(Some(theirs.to_str().unwrap())).is_err());
    s.origin = engine::Origin::Cli;
    s.save(Some(theirs.to_str().unwrap())).unwrap();
    assert_eq!(stored(&theirs).info.name, "Ours");
}

fn branch_name(plant: &Path, branch: &str) -> String {
    openecraft_core::branch::Branches::new(fsys::native(), plant).open(branch).unwrap().branch.project().unwrap().info.name
}

#[test]
fn a_host_folds_and_lets_go_of_the_folder_while_it_works_on_a_branch() {
    let dir = temp_dir("hosting-branch");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let mut s = mcp_on(&file);
    rename_in_run(&mut s, "Main").unwrap();
    assert_ne!(stored(&file).info.name, "Main", "only in the journal");
    crate::tools::branches::switch(&mut s, "agent", true).unwrap();
    assert_eq!(stored(&file).info.name, "Main", "folded before the branch");
    assert_eq!(branch_name(&plant, "agent"), "Main", "the branch starts from the last step");
    assert!(!s.is_host() && !local::is_hosted(&Native, &plant), "another program may host the folder");
    let lines = all_lines(&plant).len();
    rename_in_run(&mut s, "On the branch").unwrap();
    assert!(!s.unsaved(), "the branch has the step");
    assert!(!s.serve_clients() && s.between_calls().is_empty() && s.fold_due_in().is_none());
    s.host_folder(0);
    assert!(!s.is_host(), "never the host with the project of a branch");
    assert!(s.save(None).is_err(), "a branch is saved by itself");
    assert!(!s.is_host() && s.branch.is_some());
    assert_eq!(all_lines(&plant).len(), lines, "no line of the branch in the journal of the project");
    // Back: the host again, with the history of the project.
    s.leave_branch().unwrap();
    assert!(s.is_host() && s.can_undo());
    assert_eq!(s.project().unwrap().info.name, "Main");
    rename_in_run(&mut s, "Main again").unwrap();
    assert_eq!(all_lines(&plant).len(), lines + 1);
    s.fold_now().unwrap();
    assert_eq!((stored(&file).info.name, branch_name(&plant, "agent")), ("Main again".to_string(), "On the branch".to_string()));
}

#[test]
fn a_host_back_from_a_branch_reads_what_another_program_wrote_meanwhile() {
    let dir = temp_dir("hosting-branch-changed");
    let file = demo_folder(&dir);
    let mut s = mcp_on(&file);
    crate::tools::branches::switch(&mut s, "agent", true).unwrap();
    let mut other = mcp_on(&file);
    assert!(other.is_host());
    rename_in_run(&mut other, "Theirs").unwrap();
    drop(other);
    s.leave_branch().unwrap();
    assert!(s.is_host());
    assert_eq!(s.project().unwrap().info.name, "Theirs");
    assert!(s.take_warnings().iter().any(|w| w.contains("while the tools worked on a branch")));
    s.edit("rename_page", |p| p.pages[0].name = "Ours".into()).unwrap();
    s.commit();
    s.fold_now().unwrap();
    let both = stored(&file);
    assert_eq!((both.info.name.as_str(), both.pages[0].name.as_str()), ("Theirs", "Ours"));
}

/// The journal of the folder of `manifest` gets, from a program that ended before its fold, a rename of page 0 from a
/// name the files do not have: opening the folder leaves a conflict.
fn conflicting_rename(manifest: &Path) {
    let rename = TypedOp::SetProp { object: stored(manifest).pages[0].id, page: PROJECT, prop: PropRef::PageName, before: Value::Text("Before".into()), after: Value::Text("Ours".into()) };
    let txn = Txn::new(ClientId(1), Origin::Editor, "rename_page", 0, vec![Op::Typed(rename)]);
    let dir = manifest.parent().unwrap().join(journal::DIR);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("1-2026-12-03-dead.jsonl"), Line::at(5, 1, "dead", &txn, 0).to_json()).unwrap();
}

#[test]
fn a_host_back_from_a_branch_has_the_conflicts_that_waited() {
    let dir = temp_dir("hosting-branch-conflicts");
    let file = demo_folder(&dir);
    conflicting_rename(&file);
    let mut s = mcp_on(&file);
    assert!(s.is_host() && s.replay_conflicts().len() == 1);
    s.take_warnings();
    crate::tools::branches::switch(&mut s, "agent", true).unwrap();
    assert!(s.replay_conflicts().is_empty());
    s.leave_branch().unwrap();
    assert!(s.is_host());
    assert!(!s.take_warnings().iter().any(|w| w.contains("while the tools worked on a branch")), "nobody changed the project meanwhile");
    s.take_replayed(&[0]).unwrap();
    assert_eq!(s.project().unwrap().pages[0].name, "Ours");
}

#[test]
fn a_host_that_reads_the_folder_again_after_a_branch_keeps_the_conflicts_that_waited() {
    let dir = temp_dir("hosting-branch-conflicts-changed");
    let file = demo_folder(&dir);
    conflicting_rename(&file);
    let mut s = mcp_on(&file);
    crate::tools::branches::switch(&mut s, "agent", true).unwrap();
    let mut other = mcp_on(&file);
    rename_in_run(&mut other, "Theirs").unwrap();
    drop(other);
    s.leave_branch().unwrap();
    assert_eq!(s.project().unwrap().info.name, "Theirs");
    assert_eq!(s.replay_conflicts().len(), 1);
    s.take_replayed(&[0]).unwrap();
    assert_eq!(s.project().unwrap().pages[0].name, "Ours");
}

#[test]
fn a_host_back_from_a_branch_joins_the_program_that_has_the_folder_open_now() {
    let dir = temp_dir("hosting-branch-join");
    let file = demo_folder(&dir);
    let mut s = mcp_on(&file);
    crate::tools::branches::switch(&mut s, "agent", true).unwrap();
    let done = Arc::new(AtomicBool::new(false));
    let (ready, hosted) = channel();
    let other = std::thread::spawn({
        let (file, done) = (file.clone(), done.clone());
        move || {
            let mut other = mcp_on(&file);
            assert!(other.is_host());
            rename_in_run(&mut other, "Theirs").unwrap();
            ready.send(()).unwrap();
            while !done.load(Ordering::Relaxed) {
                other.serve_clients();
                std::thread::sleep(Duration::from_millis(5));
            }
            other.project().unwrap().info.name.clone()
        }
    });
    hosted.recv().unwrap();
    s.leave_branch().unwrap();
    assert!(!s.is_host() && s.follows_host());
    assert_eq!(s.project().unwrap().info.name, "Theirs", "read after its fold");
    rename_in_run(&mut s, "From the guest").unwrap();
    done.store(true, Ordering::Relaxed);
    assert_eq!(other.join().unwrap(), "From the guest");
}

#[test]
fn an_mcp_server_kept_on_a_branch_does_not_host_the_folder_while_it_works() {
    let dir = temp_dir("hosting-branch-kept");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let name = stored(&file).info.name;
    let mut s = session();
    s.mcp_branch = Some("agent".into());
    let input = [call(1, "open_project", serde_json::json!({ "path": file.to_str().unwrap() })), call(2, "set_project_info", serde_json::json!({ "name": "By the agent" }))].join("\n");
    crate::mcp::serve(&mut s, std::io::Cursor::new(input.into_bytes()), Output::default()).unwrap();
    assert!(!s.is_host() && s.branch.is_some());
    assert_eq!((stored(&file).info.name, branch_name(&plant, "agent")), (name, "By the agent".to_string()));
}

#[test]
fn an_author_set_while_hosting_names_the_next_lines_of_the_journal() {
    let dir = temp_dir("hosting-author");
    let file = demo_folder(&dir);
    let mut s = mcp_on(&file);
    s.set_author(Some("Ann".into()));
    rename_in_run(&mut s, "By Ann").unwrap();
    s.set_author(Some("Bob".into()));
    rename_in_run(&mut s, "By Bob").unwrap();
    s.fold_now().unwrap();
    let authors: Vec<String> = all_lines(&dir.join("plant")).into_iter().map(|l| l.author).collect();
    assert_eq!(authors, ["Ann", "Bob"]);
}

#[test]
fn a_tool_on_the_files_of_the_hosted_folder_finds_the_steps_of_the_journal() {
    let dir = temp_dir("hosting-files");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let mut s = mcp_on(&file);
    rename_in_run(&mut s, "Journaled first").unwrap();
    let shown = crate::testing::run(&mut s, "show_file", serde_json::json!({ "path": plant.join("project.json").to_str().unwrap() })).unwrap();
    assert!(shown.as_str().unwrap().contains("Journaled first"), "{shown}");
    rename_in_run(&mut s, "Journaled again").unwrap();
    let out = crate::testing::run(&mut s, "reorganize_project", serde_json::json!({ "path": file.to_str().unwrap() })).unwrap();
    let backup = PathBuf::from(out["backup"].as_str().unwrap());
    let kept = std::fs::read_dir(&backup).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    assert_eq!(stored(&kept).info.name, "Journaled again", "the copy holds the steps of the journal");
    assert_eq!(stored(&file).info.name, "Journaled again");
    assert_eq!(s.project().unwrap().info.name, "Journaled again");
}

#[test]
fn a_step_the_journal_holds_without_its_values_is_unsaved_until_a_fold() {
    let dir = temp_dir("hosting-urgent");
    let file = demo_folder(&dir);
    let mut s = mcp_on(&file);
    rename_in_run(&mut s, "Refused").unwrap();
    assert!(!s.unsaved());
    // As `journal_steps` leaves a line the journal refused, while the fold that follows fails.
    s.hosting.as_mut().unwrap().urgent = true;
    assert!(s.unsaved(), "neither in the journal nor in the files");
    s.fold_now().unwrap();
    assert!(!s.unsaved());
}

#[test]
fn a_manifest_named_without_its_folder_is_in_the_current_one() {
    let here = std::env::current_dir().unwrap();
    assert_eq!(folder_of(Path::new("P.oecproj")), Some(crate::mcp::resolve(&here)));
    let dir = temp_dir("hosting-relative");
    assert_eq!(folder_of(&dir.join("P.oecproj")), Some(crate::mcp::resolve(&dir)));
}

#[test]
fn a_step_the_host_journaled_before_it_went_without_an_answer_is_journaled_once() {
    let dir = temp_dir("hosting-unanswered");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    // A host that answers the fold of a program that joins, journals the next step it takes and
    // goes before it answers it, as a killed editor would.
    let (ready, started) = channel::<()>();
    let fake = std::thread::spawn({
        let plant = plant.clone();
        move || {
            let mut journal = Journal::open(fsys::native(), &plant, 7).unwrap();
            let host = local::Host::start(fsys::native(), &plant, 7, journal.session(), journal.seq(), "editor", Arc::new(|| {})).unwrap().unwrap();
            ready.send(()).unwrap();
            loop {
                for local::Incoming { request, reply, .. } in host.poll() {
                    assert!(reply.take());
                    match request {
                        local::Request::Apply(txn) => {
                            journal.record(&txn).unwrap();
                            journal.flush().unwrap();
                            journal.release_live();
                            drop(journal);
                            // The lock goes before the connection: the program that asked finds no host.
                            drop(host);
                            drop(reply);
                            return;
                        }
                        _ => reply.answer(local::Answer::Folded { seq: 0 }),
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    });
    started.recv().unwrap();
    let mut s = mcp_on(&file);
    assert!(!s.is_host(), "joined the host");
    rename_in_run(&mut s, "Taken before the kill").unwrap();
    fake.join().unwrap();
    assert!(s.is_host(), "took the folder over");
    // Killed before its first fold: the next program replays what the journal holds.
    s.kill_host();
    drop(s);
    // The step is in the files, and no journal holds it to be replayed again.
    let waiting: usize = journal::segments(&Native, &plant).unwrap().segments.iter().map(|s| s.lines.len()).sum();
    assert_eq!(waiting, 0, "no line of the step waits for a replay");
    assert_eq!(stored(&file).info.name, "Taken before the kill");
    let mut next = session();
    next.open(file.to_str().unwrap()).unwrap();
    assert_eq!(next.project().unwrap().info.name, "Taken before the kill");
}

#[test]
fn an_open_or_a_save_elsewhere_that_fails_keeps_the_folder_hosted() {
    let dir = temp_dir("hosting-failed-open");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let mut s = mcp_on(&file);
    let mut editor = editor_on(&file);
    follow_first(&mut s, &mut editor);
    let name = stored(&file).info.name;
    // A mistyped project, and a save into a folder that cannot be made (a file is in its way).
    assert!(s.open(dir.join("missing").join("B.oecproj").to_str().unwrap()).is_err());
    assert!(s.is_host(), "the open that failed leaves the folder hosted");
    std::fs::write(dir.join("in the way"), "").unwrap();
    assert!(s.save(Some(dir.join("in the way").join("C").join("C.oecproj").to_str().unwrap())).is_err());
    assert!(s.is_host() && local::is_hosted(&Native, &plant), "the save that failed leaves the folder hosted");
    // The next step is the journal's and the guest's, not written beside a host.
    rename_in_run(&mut s, "After the failures").unwrap();
    assert_eq!(stored(&file).info.name, name, "the files wait for a fold");
    serve_until(&mut s, &mut editor, |_, e| e.prj.info.name == "After the failures");
    assert!(editor.follows_host());
}

#[test]
fn a_step_the_agent_was_told_of_is_on_the_disk_without_a_guest() {
    let dir = temp_dir("hosting-told");
    let file = demo_folder(&dir);
    let mut s = mcp_on(&file);
    rename_in_run(&mut s, "Told").unwrap();
    let journal = &s.hosting.as_ref().unwrap().journal;
    assert_eq!(journal.status().synced, journal.seq(), "flushed before the answer");
    // Killed right after the answer: no line waits for the writer of the journal.
    s.kill_host();
    drop(s);
    let mut next = session();
    next.open(file.to_str().unwrap()).unwrap();
    assert_eq!(next.project().unwrap().info.name, "Told");
}

#[test]
fn a_hosted_folder_converted_in_place_takes_the_next_step_of_a_guest() {
    let dir = temp_dir("hosting-convert");
    let file = demo_folder(&dir);
    let mut s = mcp_on(&file);
    let mut editor = editor_on(&file);
    follow_first(&mut s, &mut editor);
    rename_in_run(&mut s, "Before the conversion").unwrap();
    crate::testing::run(&mut s, "convert_project", serde_json::json!({ "path": file.to_str().unwrap() })).unwrap();
    serve_until(&mut s, &mut editor, |_, e| e.prj.info.name == "Before the conversion");
    editor.edit(Origin::Editor, "rename_page", |p| p.pages[0].name = "From the editor".into());
    serve_until(&mut s, &mut editor, |s, e| s.project().unwrap().pages[0].name == "From the editor" && !e.dirty());
    s.fold_now().unwrap();
    assert!(s.take_warnings().is_empty());
    let files = stored(&file);
    assert_eq!((files.info.name.as_str(), files.pages[0].name.as_str()), ("Before the conversion", "From the editor"));
}

#[test]
fn a_run_over_projects_refuses_the_folder_the_mcp_server_hosts_and_runs_on_others() {
    let dir = temp_dir("hosting-run-script");
    let file = demo_folder(&dir);
    let other = demo_folder(&temp_dir("hosting-run-script-other"));
    let mut s = mcp_on(&file);
    assert!(s.hosts_path(&file));
    rename_in_run(&mut s, "Hosted").unwrap();
    let step = serde_json::json!({ "command": "set_project_info", "args": { "company": "Run" } });
    // Without the refusal the run would join this server as a guest and wait for its own answer.
    let start = Instant::now();
    for files in [file.display().to_string(), format!("{};{}", other.display(), dir.join("plant").display())] {
        let refused = crate::testing::run(&mut s, "run_script", serde_json::json!({ "files": files, "steps": [step.clone()] })).unwrap_err();
        assert!(refused.contains("open here"), "{refused}");
    }
    let refused = crate::testing::run(&mut s, "run_script", serde_json::json!({ "folder": dir.display().to_string(), "steps": [step.clone()] })).unwrap_err();
    assert!(refused.contains("open here"), "{refused}");
    assert!(start.elapsed() < Duration::from_secs(10), "refused at once");
    assert_ne!(stored(&other).info.company, "Run", "a refused run changes no project");
    let out = crate::testing::run(&mut s, "run_script", serde_json::json!({ "files": other.display().to_string(), "steps": [step] })).unwrap();
    assert_eq!(out["failed"], 0, "{out}");
    assert_eq!(stored(&other).info.company, "Run");
    assert!(s.hosts_path(&file), "the server still hosts its folder");
    assert_eq!(s.project().unwrap().info.name, "Hosted");
}

#[test]
fn an_agent_is_told_once_of_a_computer_that_waits_and_again_when_it_asks_to_edit() {
    let dir = temp_dir("hosting-asks");
    let mut s = mcp_on(&demo_folder(&dir));
    let Ok(local::Join::Joined(client)) = local::Client::join_to_read(&Native, &dir.join("plant")) else { panic!("joins the host") };
    let mut bob = client.with_device(Arc::new(share::peer::Device::generate("bob", "PC-2").unwrap()));
    let Err(local::Failed::Waiting(code, _)) = bob.fold() else { panic!("waits for the agent's user") };
    assert_eq!(s.answer_join(&code, true), Ok(false), "only what the agent was told of");
    let told = s.between_calls();
    assert!(told.len() == 1 && told[0].contains("follow the project") && told[0].contains(&code), "{told:?}");
    assert!(told[0].contains("calls itself \"bob\"") && told[0].contains("Ask your user"), "the name is a claim: {told:?}");
    assert!(s.between_calls().is_empty(), "told once");
    assert_eq!(s.answer_join("000 00", true), Ok(false));
    assert_eq!(s.answer_join(&code.replace(' ', ""), true), Ok(true));
    // The reader turns editor: a request of its own, asked for and told again.
    bob.admit(&Native);
    let Err(local::Failed::Waiting(code, _)) = bob.fold() else { panic!("asked again to edit") };
    let told = s.between_calls();
    assert!(told.len() == 1 && told[0].contains("change the project") && told[0].contains(&code), "{told:?}");
    assert!(s.answer_join(&code, false).unwrap() && s.join_requests().unwrap().is_empty());
    assert!(matches!(bob.fold(), Err(local::Failed::Denied(_))));
}

#[test]
fn the_user_of_an_mcp_server_that_hosts_answers_a_request_on_the_command_line() {
    let dir = temp_dir("hosting-terminal");
    let manifest = demo_folder(&dir);
    let server = mcp_on(&manifest);
    let Ok(local::Join::Joined(client)) = local::Client::join_to_read(&Native, &dir.join("plant")) else { panic!("joins the host") };
    let bob = client.with_device(Arc::new(share::peer::Device::generate("bob", "PC-2").unwrap()));
    let Err(local::Failed::Waiting(code, _)) = bob.since(0, 0) else { panic!("waits") };
    // The server answers the fold of the command line between its calls.
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let ended = Arc::clone(&stop);
    let serving = std::thread::scope(|scope| {
        let opening = scope.spawn(move || {
            let mut terminal = session();
            terminal.open(&manifest.display().to_string()).unwrap();
            let requests = crate::testing::run(&mut terminal, "share_requests", serde_json::json!({})).unwrap();
            let out = crate::testing::run(&mut terminal, "share_approve", serde_json::json!({ "code": code })).unwrap();
            ended.store(true, std::sync::atomic::Ordering::SeqCst);
            (requests, out)
        });
        let mut server = server;
        let start = Instant::now();
        while !stop.load(std::sync::atomic::Ordering::SeqCst) && start.elapsed() < Duration::from_secs(30) {
            server.between_calls();
            std::thread::sleep(Duration::from_millis(5));
        }
        let (requests, _) = opening.join().unwrap();
        assert_eq!(requests["requests"][0]["claimed_user"], "bob", "{requests}");
        assert_eq!(requests["host_key"], share::peer::device().unwrap().public());
        server
    });
    assert!(!matches!(bob.since(0, 0), Err(local::Failed::Waiting(..) | local::Failed::Denied(_))), "let in");
    drop(serving);
}

#[test]
fn a_transaction_sent_to_the_mcp_host_again_is_one_step() {
    let dir = temp_dir("hosting-sent-again");
    let file = demo_folder(&dir);
    let mut s = mcp_on(&file);
    let txn = Txn { sent: "0123456789abcdef".into(), ..rename_page(s.project().unwrap(), "Once") };
    let local::Answer::Applied { seq } = s.apply_for_client(txn.clone(), "") else { panic!("applied") };
    assert_eq!(s.apply_for_client(txn, ""), local::Answer::AppliedBefore { seq });
    assert_eq!(all_lines(&dir.join("plant")).len(), 1);
}

#[test]
fn a_run_sends_a_step_without_an_answer_again_under_its_name() {
    let dir = temp_dir("hosting-same-name");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let host = local::Host::start(fsys::native(), &plant, 7, "a1b2", 0, "editor", Arc::new(|| {})).unwrap().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    // Takes the first transaction without an answer.
    let fake = std::thread::spawn({
        let stop = Arc::clone(&stop);
        move || {
            let mut names = Vec::new();
            while !stop.load(Ordering::SeqCst) {
                for local::Incoming { request, reply, .. } in host.poll() {
                    assert!(reply.take());
                    match request {
                        local::Request::Apply(txn) => {
                            names.push(txn.sent);
                            if names.len() > 1 {
                                reply.answer(local::Answer::Applied { seq: names.len() as u64 });
                            }
                        }
                        _ => reply.answer(local::Answer::Folded { seq: 0 }),
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            names
        }
    });
    let mut s = mcp_on(&file);
    assert!(rename_in_run(&mut s, "First").is_err(), "no answer");
    rename_in_run(&mut s, "Second").unwrap();
    stop.store(true, Ordering::SeqCst);
    let names = fake.join().unwrap();
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(!names[0].is_empty() && names[0] == names[1] && names[1] != names[2], "{names:?}");
}

#[test]
fn the_notice_of_a_computer_that_waits_names_what_the_known_keys_warn_of() {
    use share::peer::Recognition;
    let dir = temp_dir("hosting-warns");
    let mut s = mcp_on(&demo_folder(&dir));
    let Ok(local::Join::Joined(client)) = local::Client::join_to_read(&Native, &dir.join("plant")) else { panic!("joins the host") };
    let bob = client.with_device(Arc::new(share::peer::Device::generate("ann", "PC-1").unwrap()));
    assert!(matches!(bob.fold(), Err(local::Failed::Waiting(..))));
    let mut request = s.join_requests().unwrap().remove(0);
    request.recognition = Recognition::New;
    let plain = join_notice(&request);
    assert!(plain.ends_with("share_deny keeps it out."), "{plain}");
    let warned = [
        (Recognition::Renamed { was: "eve (EVE-PC)".into() }, "met before as eve (EVE-PC) and shows another name"),
        (Recognition::DoubleCheck { like: "ann (PC-1)".into() }, "not the computer you connected with before as ann (PC-1)"),
        (Recognition::Unread, "list of known computers cannot be read"),
    ];
    for (recognition, says) in warned {
        request.recognition = recognition;
        let notice = join_notice(&request);
        assert!(notice.starts_with(&plain) && notice.contains(says), "{notice}");
    }
}

#[test]
fn a_step_made_again_after_the_project_was_opened_again_has_a_name_of_its_own() {
    let dir = temp_dir("hosting-reopened");
    let file = demo_folder(&dir);
    let host = local::Host::start(fsys::native(), &dir.join("plant"), 7, "a1b2", 0, "editor", Arc::new(|| {})).unwrap().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    // Takes every transaction without an answer.
    let fake = std::thread::spawn({
        let stop = Arc::clone(&stop);
        move || {
            let mut asked = Vec::new();
            while !stop.load(Ordering::SeqCst) {
                for local::Incoming { request, reply, .. } in host.poll() {
                    assert!(reply.take());
                    match request {
                        local::Request::Apply(txn) => asked.push(txn),
                        _ => reply.answer(local::Answer::Folded { seq: 0 }),
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            asked
        }
    });
    let mut s = mcp_on(&file);
    for _ in 0..2 {
        // Opened again each time, so that the step has the same number in the log.
        s.open(file.to_str().unwrap()).unwrap();
        assert!(rename_in_run(&mut s, "Again").is_err(), "no answer");
    }
    stop.store(true, Ordering::SeqCst);
    let asked = fake.join().unwrap();
    assert!(asked.len() == 2 && asked[0].ops == asked[1].ops, "the same step: {asked:?}");
    assert_ne!(asked[0].sent, asked[1].sent);
}
