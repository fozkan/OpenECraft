use super::*;
use crate::testing::{run, session, temp_dir};
use openecraft_core::storage::{file_check, merge, schema, Files};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../skill")
}

/// The files below a folder by their path in it, with the line ends of the repository.
fn tree(dir: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let (path, name) = entry.map(|e| (e.path(), e.file_name().into_string().unwrap())).unwrap();
        if path.is_dir() {
            found.extend(tree(&path).into_iter().map(|(inner, text)| (format!("{name}/{inner}"), text)));
        } else {
            found.insert(name, std::fs::read_to_string(path).unwrap().replace("\r\n", "\n"));
        }
    }
    found
}

#[test]
fn the_program_writes_the_skill_folder_of_the_repository() {
    let dir = temp_dir("skill-write").join("skills").join("openecraft-project-files");
    let out = run(&mut session(), "skill", json!({ "path": dir.to_str().unwrap() })).unwrap();
    let (written, kept) = (tree(&dir), tree(&repository()));
    assert_eq!(written.keys().collect::<Vec<_>>(), kept.keys().collect::<Vec<_>>(), "FILES of tools/skill.rs lists every file of skill/");
    for (name, text) in &kept {
        assert!(&written[name] == text, "{name} differs from the file of the repository");
    }
    assert_eq!((&out["files"], &out["written"], &out["replaced"], &out["other"]), (&json!(kept.len()), &json!(kept.len()), &json!([]), &json!([])));
}

#[test]
fn a_second_run_replaces_what_differs_and_names_it_and_the_files_it_leaves() {
    let dir = temp_dir("skill-again");
    let args = json!({ "path": dir.to_str().unwrap() });
    let mut s = session();
    run(&mut s, "skill", args.clone()).unwrap();
    // Of an older version, checked out with the line ends of Windows, gone, of an older version only, and the user's own.
    let page = std::fs::read_to_string(dir.join("files/page.md")).unwrap();
    std::fs::write(dir.join("files/page.md"), "older").unwrap();
    std::fs::write(dir.join("files/part.md"), std::fs::read_to_string(dir.join("files/part.md")).unwrap().replace('\n', "\r\n")).unwrap();
    std::fs::remove_file(dir.join("files/record.md")).unwrap();
    std::fs::write(dir.join("schemas/data.gone.schema.json"), "{}").unwrap();
    std::fs::write(dir.join("notes.md"), "mine").unwrap();
    let out = run(&mut s, "skill", args.clone()).unwrap();
    assert_eq!((&out["written"], &out["replaced"], &out["other"]), (&json!(2), &json!(["files/page.md"]), &json!(["schemas/data.gone.schema.json"])));
    assert_eq!(std::fs::read_to_string(dir.join("files/page.md")).unwrap(), page);
    assert!(dir.join("files/record.md").is_file() && dir.join("schemas/data.gone.schema.json").is_file());
    assert_eq!(std::fs::read_to_string(dir.join("notes.md")).unwrap(), "mine");
    assert_eq!(run(&mut s, "skill", args).unwrap()["written"], 0);
}

#[test]
fn files_that_are_not_of_the_skill_are_never_overwritten() {
    let mut s = session();
    // Another skill.
    let dir = temp_dir("skill-other");
    std::fs::write(dir.join("SKILL.md"), "---\nname: another\n---\n").unwrap();
    let err = run(&mut s, "skill", json!({ "path": dir.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("(SKILL.md)"), "{err}");
    assert_eq!(tree(&dir), BTreeMap::from([("SKILL.md".to_string(), "---\nname: another\n---\n".to_string())]), "nothing is written");
    // A project folder: its embedded files are in `files/` too.
    let dir = temp_dir("skill-project");
    run(&mut s, "new_project", json!({ "path": dir.join("p.oecproj").to_str().unwrap() })).unwrap();
    let before = tree(&dir);
    let err = run(&mut s, "skill", json!({ "path": dir.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("belongs to a project"), "{err}");
    assert_eq!(tree(&dir), before, "nothing is written");
    // Beside its own files the folder may hold the skill.
    run(&mut s, "skill", json!({ "path": dir.join(".claude/skills/openecraft-project-files").to_str().unwrap() })).unwrap();
}

/// What is wrong with the examples of a context file: the blocks ```` ```json ````, each after a paragraph that starts with the
/// path of its file in backticks.
fn wrong_examples(text: &str, schemas: &BTreeMap<String, Value>) -> Vec<String> {
    let mut wrong = Vec::new();
    let blocks: Vec<(&str, &str)> = text.split("\n```json\n").collect::<Vec<_>>().windows(2).map(|w| (w[0].trim_end().rsplit("\n\n").next().unwrap_or_default(), w[1].split("\n```").next().unwrap_or_default())).collect();
    if blocks.is_empty() {
        wrong.push("no example".to_string());
    }
    for (title, block) in blocks {
        let path = title.strip_prefix('`').and_then(|t| t.split('`').next()).unwrap_or_default();
        let content = format!("{block}\n").into_bytes();
        if schema::kind_of(path).is_none() {
            wrong.push(format!("the paragraph before the example names no file of a project: {title}"));
        }
        // The form `fmt` gives a file, without the keys its model type does not know. The manifest is none of its files.
        match merge::canonical_file(path, &content) {
            Ok(canonical) if canonical.untyped => wrong.push(format!("{path}: does not read as its type")),
            Ok(canonical) if canonical.content != content && !path.ends_with(".oecproj") => wrong.push(format!("{path}: not in the form the program writes:\n{}", String::from_utf8_lossy(&canonical.content))),
            Ok(_) => {}
            Err(e) => wrong.push(e),
        }
        let files = Files::from([(path.to_string(), content)]);
        wrong.extend(file_check::schema_findings(&files, schemas).into_iter().map(|f| format!("{}:{}: {}", f.file, f.line, f.message)));
    }
    wrong
}

fn schemas() -> BTreeMap<String, Value> {
    crate::tools::files::schemas(&Project::default()).unwrap().into_iter().map(|(kind, text)| (kind, serde_json::from_str(&text).unwrap())).collect()
}

#[test]
fn the_example_of_every_context_file_matches_its_schema() {
    let schemas = schemas();
    for (name, text) in tree(&repository().join("files")) {
        assert_eq!(wrong_examples(&text, &schemas), Vec::<String>::new(), "skill/files/{name}");
    }
}

#[test]
fn a_broken_example_is_found() {
    let schemas = schemas();
    let page = &tree(&repository().join("files"))["page.md"];
    let broken = |from: &str, to: &str| {
        assert!(page.contains(from), "{from}");
        wrong_examples(&page.replacen(from, to, 1), &schemas).join("\n")
    };
    assert_eq!(wrong_examples(page, &schemas), Vec::<String>::new());
    assert!(broken("\n```json\n", "\n```\n").contains("no example"));
    assert!(broken("  \"name\": \"", "  \"name\": 7, \"x\": \"").contains("/name"));
    assert!(broken("  \"name\": \"", "  \"gone\": 1,\n  \"name\": \"").contains("not in the form"));
    assert!(broken("  \"name\": \"", "  \"name\" \"").contains("Not a valid project file"));
}
