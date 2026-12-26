use super::*;
use crate::testing::*;
use openecraft_git::git;
use openecraft_git::setup::{workflow, WORKFLOW_FILE};
use yaml_rust2::{Yaml, YamlLoader};

fn parsed(project: &str) -> Yaml {
    YamlLoader::load_from_str(&workflow(project)).unwrap().remove(0)
}

/// The steps of all jobs of the workflow.
fn steps(yaml: &Yaml) -> Vec<Yaml> {
    let jobs = yaml["jobs"].as_hash().unwrap();
    jobs.iter().flat_map(|(_, job)| job["steps"].as_vec().unwrap().clone()).collect()
}

#[test]
fn the_workflow_is_yaml_with_the_least_rights() {
    let yaml = parsed("./plant/Plant.oecproj");
    assert_eq!(yaml["on"].as_str(), Some("pull_request"), "never pull_request_target");
    assert_eq!(yaml["env"]["PROJECT"].as_str(), Some("./plant/Plant.oecproj"));
    assert_eq!(yaml["env"]["VERSION"].as_str(), Some(env!("CARGO_PKG_VERSION")));
    assert!(yaml["permissions"].as_hash().unwrap().is_empty());
    let rights = |job: &str| -> Vec<(String, String)> {
        let given = yaml["jobs"][job]["permissions"].as_hash().unwrap();
        given.iter().map(|(k, v)| (k.as_str().unwrap().into(), v.as_str().unwrap().into())).collect()
    };
    assert_eq!(rights("check"), [("contents".to_string(), "read".to_string())]);
    assert_eq!(rights("comment"), [("pull-requests".to_string(), "write".to_string())]);
    // The job that may write takes nothing of the pull request but the list.
    let comment = yaml["jobs"]["comment"]["steps"].as_vec().unwrap();
    assert!(comment.iter().all(|s| !s["uses"].as_str().unwrap_or_default().starts_with("actions/checkout") && !s["run"].as_str().unwrap_or_default().contains("openecraft-cli")));
    // The list names its commit, and a failed request for the comments ends the script (no pipe takes its status).
    let scripts: Vec<String> = steps(&yaml).iter().filter_map(|s| s["run"].as_str().map(str::to_string)).collect();
    assert!(scripts.iter().any(|s| s.contains("\"$COMMIT\"")));
    let asks: Vec<&str> = scripts.iter().flat_map(|s| s.lines()).filter(|l| l.contains("$(gh ")).collect();
    assert!(!asks.is_empty() && asks.iter().all(|l| l.starts_with("ids=\"$(gh api ") && l.ends_with("')\"")), "{asks:?}");
    let ci = include_str!("../../../../.github/workflows/ci.yml");
    for step in steps(&yaml) {
        if let Some(action) = step["uses"].as_str() {
            assert!(ci.contains(&format!("uses: {action}")), "{action} is not the version this repository uses");
        }
        assert!(!step["run"].as_str().unwrap_or_default().contains("${{"), "text of the event reaches a script only through the environment: {step:?}");
    }
}

/// The name of any project folder stays text: no YAML and no expression of GitHub.
#[test]
fn the_workflow_quotes_the_project() {
    assert_eq!(parsed("./Jo's: #1/P.oecproj")["env"]["PROJECT"].as_str(), Some("./Jo's: #1/P.oecproj"));
    assert_eq!(parsed("./${{ x }}.oecproj")["env"]["PROJECT"].as_str(), Some("./${{ '${{' }} x }}.oecproj"));
}

/// Every command of the workflow is one of this program, with parameters it takes.
#[test]
fn the_workflow_names_commands_that_exist() {
    let session = session();
    let mut commands = Vec::new();
    for run in steps(&parsed("./P.oecproj")).iter().filter_map(|s| s["run"].as_str()) {
        for line in run.lines().filter_map(|l| l.trim().strip_prefix("openecraft-cli ")) {
            let argv: Vec<String> = line.split_whitespace().map(|w| w.trim_matches('"').to_string()).collect();
            let name = crate::args::parse(&argv).unwrap().command.unwrap();
            let tool = crate::tools::lookup(&session, &name).unwrap_or_else(|| panic!("no command {name}"));
            let names: Vec<&str> = tool.params().iter().map(|p| p.name.as_ref()).collect();
            let call = crate::args::parse_for(&argv, &names).unwrap();
            assert!(call.words.is_empty() && call.options.project.is_some() == tool.needs_project(), "{line}");
            let values = crate::tools::from_cli(tool.clone(), None, &call.params).unwrap();
            openecraft_api::params::check(tool.params(), &values).unwrap();
            commands.push(name);
        }
    }
    assert_eq!(commands, ["check_files", "check", "changed_pages"]);
}

#[test]
fn setup_git_writes_the_workflow_and_keeps_a_changed_one() {
    let repo = temp_dir("setup-git-workflow");
    if let Err(e) = git(&repo, &["init", "-q"], None) {
        assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
        eprintln!("skipped: no git on this computer ({e})");
        return;
    }
    let mut s = session();
    let call = |dir: &Path| json!({ "path": dir.to_str().unwrap(), "workflow": true });
    let file = repo.join(WORKFLOW_FILE);
    assert!(run(&mut s, "setup_git", call(&repo)).is_err(), "no project there");
    assert!(!file.exists());
    let dir = repo.join("plant");
    openecraft_core::store::ProjectFolder::create(&dir, &openecraft_core::sample::demo_project()).unwrap();
    // An MCP server confined to the project folder writes nothing in the repository around it.
    s.mcp_root = Some(dir.clone());
    assert!(run(&mut s, "setup_git", call(&dir)).is_err() && write_workflow(&dir, Some(&dir)).is_err());
    assert!(!file.exists());
    s.mcp_root = None;
    assert!(run(&mut s, "setup_git", json!({ "path": dir.to_str().unwrap() })).unwrap().get("workflow").is_none());
    assert!(!file.exists(), "only when asked");

    assert_eq!(run(&mut s, "setup_git", call(&dir)).unwrap()["workflow"]["written"], true);
    let text = std::fs::read_to_string(&file).unwrap();
    let project = YamlLoader::load_from_str(&text).unwrap()[0]["env"]["PROJECT"].as_str().unwrap().to_string();
    assert!(project.starts_with("./plant/") && repo.join(&project).is_file(), "{project}");
    // Written again it is the same, also with the line ends of a checkout on Windows.
    std::fs::write(&file, text.replace('\n', "\r\n")).unwrap();
    let out = run(&mut s, "setup_git", call(&dir)).unwrap();
    assert!(out["workflow"]["written"] == false && out["workflow"].get("note").is_none(), "{out}");
    std::fs::write(&file, "name: mine\n").unwrap();
    let out = run(&mut s, "setup_git", call(&dir)).unwrap();
    assert!(out["workflow"]["written"] == false && out["workflow"].get("note").is_some(), "{out}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "name: mine\n");
}

#[test]
fn the_list_holds_names_as_text_and_fits_a_comment() {
    let names: Vec<String> = (0..500).map(|i| format!("@user `<img>` [x](y)\n# {i} {}", "ü".repeat(300))).collect();
    let text = list(&names, &names, Some("bad\n`@all`"));
    assert!(text.chars().count() < 60_000, "{}", text.chars().count());
    for line in text.lines().filter(|l| l.contains('@')) {
        let shown = line.trim_start_matches("- ");
        assert!(shown.starts_with('`') && shown.ends_with('`') && shown.matches('`').count() == 2, "{line}");
    }
    assert!(!list(&[], &[], None).contains("Removed"), "only what there is");
}
