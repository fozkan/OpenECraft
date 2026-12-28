//! A script stored in the project starts by itself after the change it names, the same on the command line and over MCP
//! (roadmap 2.44): the built program, with the variable that allows it.

use openecraft_core::model::{Page, Project};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

const TRIGGERS: &str = "OPENECRAFT_SCRIPT_TRIGGERS";

/// A new project as a file in a folder of its own, removed at the end.
struct Plant(PathBuf);

impl Plant {
    fn new(name: &str) -> Plant {
        let dir = std::env::temp_dir().join(format!("openecraft-script-events-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("plant.oec"), Project::new_default().to_json()).unwrap();
        Plant(dir)
    }

    /// The program in the folder, with the scripts `allowed` to start by themselves and nothing of the user's own settings.
    fn program(&self, allowed: Option<&str>) -> Command {
        let mut program = Command::new(env!("CARGO_BIN_EXE_openecraft-cli"));
        for name in [TRIGGERS, "OPENECRAFT_PLUGINS", "OPENECRAFT_MCP_ROOT", "OPENECRAFT_PROJECT_SERVER"] {
            program.env_remove(name);
        }
        program.current_dir(&self.0).env("OPENECRAFT_INSTALLED_PLUGINS", self.0.join("plugins"));
        program.envs(allowed.map(|names| (TRIGGERS, names)));
        program
    }

    /// The answer of a command on the project.
    fn run(&self, allowed: Option<&str>, args: &[&str]) -> Value {
        let out = self.program(allowed).args(["--lang", "en", "--project", "plant.oec"]).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap_or_default()
    }

    /// The answers of tools called one after the other in one MCP server.
    fn over_mcp(&self, allowed: Option<&str>, calls: &[(&str, Value)]) -> Vec<String> {
        let mut server = self.program(allowed).arg("mcp").env("OPENECRAFT_MCP_TOOLS", "*").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let (mut to, mut from) = (server.stdin.take().unwrap(), BufReader::new(server.stdout.take().unwrap()));
        let mut ask = |id: usize, method: &str, params: Value| -> Value {
            writeln!(to, "{}", json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).unwrap();
            loop {
                let mut line = String::new();
                assert!(from.read_line(&mut line).unwrap() > 0, "the server ended");
                let mut answer: Value = serde_json::from_str(&line).unwrap();
                if answer["id"] == id {
                    return answer["result"].take();
                }
            }
        };
        ask(0, "initialize", json!({ "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } }));
        let mut texts = Vec::new();
        for (i, (name, args)) in calls.iter().enumerate() {
            let result = ask(i + 1, "tools/call", json!({ "name": name, "arguments": args }));
            assert_eq!(result["isError"], false, "{name}: {result}");
            texts.push(result["content"][0]["text"].as_str().unwrap_or_default().to_string());
        }
        // The server ends with its input.
        drop(to);
        assert!(server.wait().unwrap().success());
        texts
    }

    /// Page 1 in the file.
    fn page(&self, file: &str) -> Page {
        let project = Project::from_json(&std::fs::read_to_string(self.0.join(file)).unwrap()).unwrap();
        project.pages.iter().find(|p| p.name == "1").unwrap().clone()
    }

    fn description(&self, file: &str) -> String {
        self.page(file).description.clone()
    }
}

impl Drop for Plant {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes the id of every symbol placed into the description of page 1.
fn marking() -> Value {
    json!({
        "name": "mark", "on": { "kinds": ["created"], "objects": ["symbol"] },
        "params": [{ "name": "created", "kind": "ids", "required": true, "help": "" }],
        "steps": [{ "command": "set_page", "for_each": "created", "args": { "page": "1", "description": { "=": "\"Symbol \" & item" } } }]
    })
}

/// Whether the answer says that the script was not allowed to run.
fn held_back(answer: &str) -> bool {
    answer.contains("mark") && answer.contains(TRIGGERS)
}

#[test]
fn an_event_starts_a_stored_script_on_the_command_line() {
    let plant = Plant::new("cli");
    let place = |x| ["place_symbol", "--page", "1", "--symbol", "coil", "--x", x, "--y", "40"];
    let before = plant.description("plant.oec");
    plant.run(None, &["define_script", "--definition", &marking().to_string()]);

    let placed = plant.run(None, &place("40"));
    assert!(held_back(&placed.to_string()), "{placed}");
    assert_eq!(plant.description("plant.oec"), before);

    let placed = plant.run(Some("mark"), &place("80"));
    assert_eq!(plant.description("plant.oec"), format!("Symbol {}", placed["id"]), "{placed}");
    // Another change does not start it.
    plant.run(Some("mark"), &["set_page", "--page", "1", "--description", "By hand"]);
    assert_eq!(plant.description("plant.oec"), "By hand");
}

#[test]
fn an_event_starts_a_stored_script_over_mcp() {
    let plant = Plant::new("mcp");
    let before = plant.description("plant.oec");
    let start = [("open_project", json!({ "path": "plant.oec" })), ("define_script", json!({ "definition": marking() })), ("place_symbol", json!({ "page": "1", "symbol": "coil", "x": 40, "y": 40 }))];
    let save = |path: &str| ("save_project", json!({ "path": path }));

    let texts = plant.over_mcp(None, &[&start[..], &[save("held.oec")]].concat());
    assert!(held_back(&texts[2]), "{}", texts[2]);
    assert_eq!(plant.description("held.oec"), before);

    let texts = plant.over_mcp(Some("mark"), &[&start[..], &[save("ran.oec")]].concat());
    let placed: Value = serde_json::from_str(&texts[2]).unwrap();
    assert_eq!(plant.description("ran.oec"), format!("Symbol {}", placed["id"]), "{placed}");
    // The step of the script undoes alone (without a save between, which adds a step when it gives devices their ids).
    plant.over_mcp(Some("mark"), &[&start[..], &[("undo", json!({})), save("undone.oec")]].concat());
    assert_eq!((plant.description("undone.oec"), plant.page("undone.oec").symbols.len()), (before, 1));
}
