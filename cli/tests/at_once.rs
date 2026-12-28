//! Several command lines on one project folder at the same time: no change is lost without a word. The built program.

use openecraft_core::model::Project;
use openecraft_core::store::{layout, ProjectFolder};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

/// A project folder of the demo project and its manifest.
fn folder(name: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-at-once-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &openecraft_core::sample::demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    (dir, manifest)
}

fn start(manifest: &Path, args: &[&str]) -> Child {
    let mut program = Command::new(env!("CARGO_BIN_EXE_openecraft-cli"));
    for name in ["OPENECRAFT_PLUGINS", "OPENECRAFT_MCP_ROOT", "OPENECRAFT_PROJECT_SERVER"] {
        program.env_remove(name);
    }
    let dir = manifest.parent().unwrap().parent().unwrap();
    // The record of the working copies of this computer is the test's own.
    program.env("OPENECRAFT_SCRIPT_TRIGGERS", "mark").env("OPENECRAFT_INSTALLED_PLUGINS", dir.join("plugins")).env("HOME", dir).env("XDG_DATA_HOME", dir.join("data")).env("LOCALAPPDATA", dir.join("data"));
    program.args(["--lang", "en", "--project", manifest.to_str().unwrap()]).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
}

/// Starts all of `runs` together and waits for them.
fn at_once(manifest: &Path, runs: &[Vec<String>]) -> Vec<Output> {
    let started: Vec<Child> = runs.iter().map(|args| start(manifest, &args.iter().map(String::as_str).collect::<Vec<_>>())).collect();
    started.into_iter().map(|child| child.wait_with_output().unwrap()).collect()
}

fn words(line: &str) -> Vec<String> {
    line.split(' ').map(String::from).collect()
}

fn read(manifest: &Path) -> Project {
    ProjectFolder::open(manifest).unwrap().load().unwrap().project
}

/// How many steps of `command` the history of the project folder has.
fn steps(manifest: &Path, command: &str) -> usize {
    fn files(dir: &Path) -> Vec<PathBuf> {
        let entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
        entries.into_iter().flat_map(|p| if p.is_dir() { files(&p) } else { vec![p] }).collect()
    }
    let named = format!("\"command\":\"{command}\"");
    files(&manifest.parent().unwrap().join("history")).iter().map(|file| std::fs::read_to_string(file).unwrap().lines().filter(|line| line.contains(&named)).count()).sum()
}

/// The ids of the objects of the project that are used more than once.
fn repeated_ids(prj: &Project) -> Vec<u64> {
    let mut ids: Vec<u64> = prj.pages.iter().flat_map(|p| std::iter::once(p.id).chain(p.texts.iter().map(|t| t.id)).chain(p.symbols.iter().map(|s| s.id))).collect();
    ids.sort_unstable();
    ids.windows(2).filter(|w| w[0] == w[1]).map(|w| w[0]).collect()
}

#[test]
fn the_changes_of_command_lines_started_together_are_all_there() {
    for round in 0..4 {
        let (dir, manifest) = folder(&format!("texts-{round}"));
        let runs: Vec<Vec<String>> = (0..6).map(|i| words(&format!("add_text --page 2 --x {} --y 20 --text Text{i}", 20 + 10 * i))).collect();
        let done = at_once(&manifest, &runs);
        let prj = read(&manifest);
        let texts: Vec<&str> = prj.pages.iter().flat_map(|p| &p.texts).map(|t| t.text.as_str()).collect();
        for (i, out) in done.iter().enumerate() {
            let told = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{told}");
            assert!(texts.contains(&format!("Text{i}").as_str()), "round {round}: Text{i} is lost without a word: {told}");
        }
        assert_eq!(repeated_ids(&prj), Vec::<u64>::new(), "round {round}");
        // A command that ran again is in the history once.
        assert_eq!(steps(&manifest, "add_text"), done.len(), "round {round}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn commands_started_together_end_as_if_one_ran_after_the_other() {
    for round in 0..4 {
        one_name_twice(round);
    }
}

fn one_name_twice(round: u32) {
    let (dir, manifest) = folder(&format!("names-{round}"));
    // One name twice: the second one is refused as it would be alone.
    let done = at_once(&manifest, &[words("add_page --name N1"), words("add_page --name N1")]);
    let mut codes: Vec<i32> = done.iter().map(|out| out.status.code().unwrap()).collect();
    codes.sort_unstable();
    let named = |prj: &Project| prj.pages.iter().filter(|p| p.name == "N1").count();
    assert_eq!(steps(&manifest, "add_page"), 1);
    let refused = done.iter().find(|out| !out.status.success()).expect("one is refused");
    assert!(refused.stdout.is_empty() && String::from_utf8_lossy(&refused.stderr).contains("N1 already exists"), "only the last run answers: {refused:?}");
    let alone = start(&manifest, &["add_page", "--name", "N1"]).wait_with_output().unwrap().status.code().unwrap();
    assert_ne!(alone, 0, "the name is taken");
    assert_eq!((codes, named(&read(&manifest))), (vec![0, alone], 1));
    let _ = std::fs::remove_dir_all(dir);
}

/// The second run starts at a chosen moment of the first one's save.
#[test]
fn a_run_that_starts_while_another_one_saves_loses_nothing() {
    for moment in ["pages", ".save/fold.json"] {
        for round in 0..3 {
            let (dir, manifest) = folder(&format!("moment-{}-{round}", moment.len()));
            let plant = manifest.parent().unwrap().to_path_buf();
            let mut first = start(&manifest, &["add_text", "--page", "2", "--x", "20", "--y", "20", "--text", "First"]);
            let there = || match moment {
                "pages" => std::fs::read_dir(plant.join("pages")).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp")),
                file => plant.join(file).exists() || plant.join(format!("{file}.tmp")).exists(),
            };
            while !there() && first.try_wait().unwrap().is_none() {
                std::hint::spin_loop();
            }
            let second = start(&manifest, &["add_text", "--page", "2", "--x", "40", "--y", "20", "--text", "Second"]).wait_with_output().unwrap();
            let first = first.wait_with_output().unwrap();
            assert!(first.status.success() && second.status.success(), "{} {}", String::from_utf8_lossy(&first.stderr), String::from_utf8_lossy(&second.stderr));
            let prj = read(&manifest);
            for text in ["First", "Second"] {
                assert!(prj.pages.iter().any(|p| p.texts.iter().any(|t| t.text == text)), "{moment}, round {round}: {text} is lost");
            }
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Another program keeps the folder for longer than a command waits, and changes a page meanwhile.
#[test]
fn a_command_that_waited_too_long_runs_again_too() {
    let (dir, manifest) = folder("long-turn");
    let plant = manifest.parent().unwrap();
    let held = openecraft_core::store::fold::turn(&openecraft_core::fsys::Native, plant).unwrap();
    let run = start(&manifest, &["add_text", "--page", "2", "--x", "20", "--y", "20", "--text", "Waited"]);
    std::thread::sleep(std::time::Duration::from_secs(5));
    let id = read(&manifest).pages[1].id;
    let page = plant.join(format!("pages/{id}.json"));
    let mut theirs: serde_json::Value = serde_json::from_slice(&std::fs::read(&page).unwrap()).unwrap();
    theirs["description"] = "Theirs".into();
    std::fs::write(&page, serde_json::to_vec(&theirs).unwrap()).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(7));
    drop(held);
    let done = run.wait_with_output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let prj = read(&manifest);
    assert_eq!(prj.pages[1].description, "Theirs");
    assert_eq!(prj.pages[1].texts.iter().filter(|t| t.text == "Waited").count(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

fn texts_of(prj: &Project) -> Vec<String> {
    prj.pages.iter().flat_map(|p| &p.texts).map(|t| t.text.clone()).collect()
}

/// The tools that do not run again, on one page and on two: every object is there under an id of its own.
#[test]
fn batches_and_scripts_started_together_give_no_id_twice() {
    for round in 0..12 {
        let (dir, manifest) = folder(&format!("ids-{round}"));
        let page = |i: usize| if round % 2 == 0 { 2 } else { i % 2 + 2 };
        let steps = |i: usize| {
            let add = |n: usize| format!(r#"{{"command":"add_text","args":{{"page":"{}","x":{},"y":{},"text":"Text{i}-{n}"}}}}"#, page(i), 20 + 10 * i, 20 + 10 * n);
            format!("[{},{}]", add(0), add(1))
        };
        let run = |i: usize| -> Vec<String> {
            if i < 3 { vec!["batch".into(), "--steps".into(), steps(i)] } else { vec!["run_script".into(), "--files".into(), manifest.display().to_string(), "--steps".into(), steps(i)] }
        };
        let done = at_once(&manifest, &(0..5).map(run).collect::<Vec<_>>());
        let prj = read(&manifest);
        for (i, out) in done.iter().enumerate() {
            assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            for n in 0..2 {
                assert_eq!(texts_of(&prj).iter().filter(|t| **t == format!("Text{i}-{n}")).count(), 1, "round {round}: Text{i}-{n}");
            }
        }
        assert_eq!(repeated_ids(&prj), Vec::<u64>::new(), "round {round}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A script that answers a new symbol with a text, while other commands add to the page.
#[test]
fn what_a_script_adds_beside_other_commands_is_there_once() {
    let script = r#"{"name":"mark","on":{"kinds":["created"],"objects":["symbol"]},"params":[{"name":"created","kind":"ids","required":true,"help":""}],
        "steps":[{"command":"add_text","for_each":"created","args":{"page":"2","x":10,"y":10,"text":{"=":"\"Mark \" & item"}}}]}"#;
    for round in 0..6 {
        let (dir, manifest) = folder(&format!("script-{round}"));
        assert!(start(&manifest, &["define_script", "--definition", script]).wait_with_output().unwrap().status.success());
        let before = read(&manifest).pages.iter().map(|p| p.symbols.len()).sum::<usize>();
        let runs: Vec<Vec<String>> = (0..4).map(|i| if i % 2 == 0 { words(&format!("place_symbol --page 2 --symbol coil --x {} --y 60", 40 + 20 * i)) } else { words(&format!("add_text --page 2 --x {} --y 20 --text Text{i}", 20 + 10 * i)) }).collect();
        for out in at_once(&manifest, &runs) {
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        }
        let prj = read(&manifest);
        assert_eq!(prj.pages.iter().map(|p| p.symbols.len()).sum::<usize>(), before + 2, "round {round}");
        let texts = texts_of(&prj);
        assert_eq!(texts.iter().filter(|t| t.starts_with("Mark ")).count(), 2, "round {round}: {texts:?}");
        assert!(["Text1", "Text3"].iter().all(|t| texts.iter().filter(|x| x == t).count() == 1), "round {round}: {texts:?}");
        assert_eq!(repeated_ids(&prj), Vec::<u64>::new(), "round {round}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
