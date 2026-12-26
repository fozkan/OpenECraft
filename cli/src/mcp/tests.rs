use super::*;
use crate::testing::session;
use serde_json::json;

/// The parameters of a built-in tool or command.
fn params_of(tool: &str) -> Vec<Param> {
    tools::params_of(&session().plugins, tool)
}

fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn call_tool(s: &mut Session, name: &str, args: Value) -> Value {
    handle(s, &request(9, "tools/call", json!({ "name": name, "arguments": args }))).unwrap()["result"].clone()
}

#[test]
fn initialize_negotiates_the_protocol_version() {
    let mut s = session();
    let r = handle(&mut s, &request(1, "initialize", json!({ "protocolVersion": "2025-03-26", "capabilities": {} }))).unwrap();
    assert_eq!(r["id"], 1);
    assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
    assert!(r["result"]["capabilities"]["tools"].is_object());
    assert_eq!(r["result"]["serverInfo"]["name"], "openecraft");
    let r = handle(&mut s, &request(2, "initialize", json!({ "protocolVersion": "1999-01-01" }))).unwrap();
    assert_eq!(r["result"]["protocolVersion"], "2025-11-25", "the newest handshake revision");
}

#[test]
fn lists_every_tool_with_its_schema() {
    let mut s = session();
    let mut listed = Vec::new();
    let mut cursor = None;
    loop {
        let params = cursor.take().map_or_else(|| json!({}), |c: String| json!({ "cursor": c }));
        let r = handle(&mut s, &request(1, "tools/list", params)).unwrap();
        listed.extend(r["result"]["tools"].as_array().unwrap().iter().cloned());
        match r["result"]["nextCursor"].as_str() {
            Some(next) => cursor = Some(next.to_string()),
            None => break,
        }
    }
    assert_eq!(listed.len(), tools::entries(&s).len());
    assert!(listed.len() > tools::all().count(), "commands of the built-in plugins");
    let connect = listed.iter().find(|t| t["name"] == "connect").unwrap();
    assert!(connect["description"].as_str().unwrap().contains("connection points"));
    assert_eq!(connect["inputSchema"]["type"], "object");
    // Every array says what it holds: providers refuse a tool list with one that does not.
    fn arrays_have_items(v: &Value, at: &str) {
        match v {
            Value::Object(m) => {
                if m.get("type") == Some(&json!("array")) || m.get("type") == Some(&json!(["array", "null"])) {
                    assert!(m.contains_key("items"), "{at}");
                }
                m.iter().for_each(|(k, v)| arrays_have_items(v, &format!("{at}.{k}")));
            }
            Value::Array(a) => a.iter().for_each(|v| arrays_have_items(v, at)),
            _ => {}
        }
    }
    for t in &listed {
        arrays_have_items(&t["inputSchema"], t["name"].as_str().unwrap());
    }
    let batch = listed.iter().find(|t| t["name"] == "batch").unwrap();
    assert_eq!(batch["inputSchema"]["properties"]["steps"]["items"]["required"], json!(["command"]));
}

#[test]
fn tool_calls_return_text_and_tool_errors() {
    let mut s = session();
    let r = call_tool(&mut s, "new_project", json!({ "demo": true }));
    assert_eq!(r["isError"], false);
    let info: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(info["errors"], 0);

    let svg = call_tool(&mut s, "export", json!({ "format": "svg", "page": "1" }));
    assert!(svg["content"][0]["text"].as_str().unwrap().starts_with("<"));

    let r = call_tool(&mut s, "get_page", json!({ "page": "nope" }));
    assert_eq!(r["isError"], true);
    assert_eq!(r["content"][0]["text"], "No page named nope");
}

#[test]
fn protocol_errors() {
    let mut s = session();
    let r = handle(&mut s, &request(1, "resources/list", json!({}))).unwrap();
    assert_eq!(r["error"]["code"], -32601);
    let r = handle(&mut s, &request(2, "tools/call", json!({ "name": "fly" }))).unwrap();
    assert_eq!(r["error"]["code"], -32602);
    let r = handle(&mut s, &request(3, "tools/call", json!({ "name": "list_pages", "arguments": [] }))).unwrap();
    assert_eq!(r["error"]["code"], -32602);
    assert_eq!(handle(&mut s, &json!({ "jsonrpc": "2.0", "id": 4 })).unwrap()["error"]["code"], -32600);
}

#[test]
fn notifications_and_responses_get_no_answer() {
    let mut s = session();
    assert!(handle(&mut s, &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
    assert!(handle(&mut s, &json!({ "jsonrpc": "2.0", "id": 5, "result": {} })).is_none());
}

#[test]
fn serves_one_message_per_line() {
    let mut s = session();
    let input = [
        request(1, "initialize", json!({ "protocolVersion": PROTOCOL_VERSION })).to_string(),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(),
        String::new(),
        "{ not json".into(),
        request(2, "tools/call", json!({ "name": "new_project", "arguments": {} })).to_string(),
        request(3, "tools/call", json!({ "name": "list_pages" })).to_string(),
    ]
    .join("\n");
    let mut out = Vec::new();
    serve(&mut s, std::io::Cursor::new(input.into_bytes()), &mut out).unwrap();
    let replies: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(replies.len(), 4);
    assert_eq!(replies[1]["error"]["code"], -32700);
    assert_eq!(replies[3]["id"], 3);
    assert_eq!(replies[3]["result"]["isError"], false, "the project stays open between calls");
}

#[test]
fn the_offered_tools_can_be_limited() {
    let mut s = session();
    s.mcp_tools = vec!["new_project".into(), "parts_*".into()];
    s.mcp_tools_restricted = true;
    let r = handle(&mut s, &request(1, "tools/list", json!({}))).unwrap();
    let names: Vec<&str> = r["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"new_project") && names.contains(&"parts_search"));
    let meta = |n: &str| META.iter().any(|(m, ..)| *m == n);
    assert!(names.iter().all(|n| *n == "new_project" || n.starts_with("parts_") || meta(n)), "{names:?}");
    let r = handle(&mut s, &request(2, "tools/call", json!({ "name": "check", "arguments": {} }))).unwrap();
    assert_eq!(r["error"]["code"], -32602);
    // The meta tools cannot cross the limit either.
    let r = call_tool(&mut s, "call_tool", json!({ "name": "check", "arguments": {} }));
    assert_eq!(r["structuredContent"]["code"], "refused", "{r}");
    assert_eq!(call_tool(&mut s, "describe_tool", json!({ "name": "check" }))["structuredContent"]["code"], "refused");
    let found = text(&call_tool(&mut s, "find_tools", json!({ "query": "check" })));
    assert!(found["tools"].as_array().unwrap().iter().all(|t| t["name"] != "check"), "{found}");
}

#[test]
fn batch_and_run_script_stay_inside_a_restricted_offer() {
    let mut s = session();
    s.mcp_tools = vec!["new_project".into(), "batch".into(), "run_script".into(), "list_pages".into()];
    s.mcp_tools_restricted = true;
    call_tool(&mut s, "new_project", json!({ "demo": true }));
    // A step the offer does not name is refused, also nested in a batch.
    let step = json!({ "command": "routing_rules", "args": {} });
    let r = call_tool(&mut s, "batch", json!({ "steps": [step] }));
    assert_eq!(r["structuredContent"]["code"], "refused", "{r}");
    let nested = json!({ "command": "batch", "args": { "steps": [{ "command": "routing_rules", "args": {} }] } });
    assert_eq!(call_tool(&mut s, "batch", json!({ "steps": [nested] }))["structuredContent"]["code"], "refused");
    // Steps inside the offer run.
    let ok = json!({ "command": "list_pages", "args": {} });
    assert_eq!(call_tool(&mut s, "batch", json!({ "steps": [ok] }))["isError"], false);
    // run_script too, before any project is opened.
    let r = call_tool(
        &mut s,
        "run_script",
        json!({ "files": "plan.oec", "steps": [{ "command": "set_project_info", "args": { "company": "PWNED" } }] }),
    );
    assert_eq!(r["structuredContent"]["code"], "refused", "{r}");
}

#[test]
fn files_stay_in_the_root_folder() {
    let root = std::env::temp_dir().join(format!("oec-mcp-root-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut s = session();
    s.mcp_root = Some(root.clone());
    // Built-in templates are names, not files.
    assert_eq!(call_tool(&mut s, "new_project", json!({ "template": "Machine" }))["isError"], false);
    let inside = root.join("plan.oec");
    let r = call_tool(&mut s, "save_project", json!({ "path": inside.display().to_string() }));
    assert_eq!(r["isError"], false, "{r}");
    assert!(inside.exists());
    for outside in [std::env::temp_dir().join("oec-elsewhere.oec"), root.join("..").join("oec-escaped.oec")] {
        let r = call_tool(&mut s, "save_project", json!({ "path": outside.display().to_string() }));
        assert_eq!(r["isError"], true, "{}", outside.display());
        assert!(r["content"][0]["text"].as_str().unwrap().contains("OPENECRAFT_MCP_ROOT"));
        assert!(!outside.exists());
    }
    let r = call_tool(&mut s, "new_project", json!({ "template": std::env::temp_dir().join("t.oec").display().to_string() }));
    assert_eq!(r["isError"], true);
    // The files of the commands of a batch too.
    let outside = std::env::temp_dir().join("oec-elsewhere.dxf").display().to_string();
    let step = json!({ "command": "set_reference_drawing", "args": { "reference": "R1", "path": outside } });
    let r = call_tool(&mut s, "batch", json!({ "steps": [step] }));
    assert_eq!(r["isError"], true, "{r}");
    assert!(r["content"][0]["text"].as_str().unwrap().contains("OPENECRAFT_MCP_ROOT"), "{r}");
    // And those of the steps of a run over several projects, before any project is opened; the project open here stays.
    let step = json!({ "command": "save_project", "args": { "path": std::env::temp_dir().join("oec-run-elsewhere.oec").display().to_string() } });
    let r = call_tool(&mut s, "run_script", json!({ "files": inside.display().to_string(), "steps": [step] }));
    assert_eq!(r["isError"], true, "{r}");
    assert!(r["content"][0]["text"].as_str().unwrap().contains("OPENECRAFT_MCP_ROOT"), "{r}");
    let r = call_tool(&mut s, "run_script", json!({ "files": "plan.oec", "steps": [{ "command": "set_project_info", "args": { "company": "Run" } }] }));
    let report: serde_json::Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!((r["isError"].as_bool(), report["failed"].as_u64(), report["results"][0]["ok"].as_bool()), (Some(false), Some(0), Some(true)), "{r}");
    assert!(s.project().is_ok());
    // A batch among the steps names its files as it would alone.
    let master = json!({ "command": "set_library_master", "args": { "folder": std::env::temp_dir().join("oec-elsewhere").display().to_string() } });
    let r = call_tool(&mut s, "run_script", json!({ "files": "plan.oec", "steps": [{ "command": "batch", "args": { "steps": [master] } }] }));
    let report: serde_json::Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!((report["results"][0]["ok"].as_bool(), report["results"][0]["code"].as_str()), (Some(false), Some("refused")), "{r}");
    assert!(report["results"][0]["error"].as_str().unwrap().contains("OPENECRAFT_MCP_ROOT"), "{r}");
    // A project whose file name is only dots does not lead the files named after it out of the folder.
    let dots = root.join("...oec");
    std::fs::copy(&inside, &dots).unwrap();
    let step = json!({ "command": "save_project", "args": { "path": "{project}/escaped.oec" } });
    let r = call_tool(&mut s, "run_script", json!({ "files": dots.display().to_string(), "steps": [step] }));
    let report: serde_json::Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!((report["results"][0]["ok"].as_bool(), report["results"][0]["code"].as_str()), (Some(false), Some("refused")), "{r}");
    assert!(!root.join("..").join("escaped.oec").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn listed_project_files_and_macro_libraries_stay_in_the_root_folder() {
    let root = crate::testing::temp_dir("mcp-lists");
    let elsewhere = crate::testing::temp_dir("mcp-lists-elsewhere");
    let mut s = session();
    s.mcp_root = Some(root.clone());
    let outside = elsewhere.join("other.oec");
    std::fs::write(&outside, openecraft_core::sample::demo_project().to_json()).unwrap();
    let before = std::fs::read(&outside).unwrap();
    let inside = root.join("plan.oec").display().to_string();
    let files = format!("{inside}; {}", outside.display());
    let r = call_tool(&mut s, "batch_project_properties", json!({ "files": files, "set": { "company": "Mallory" } }));
    assert_eq!(r["isError"], true, "{r}");
    assert!(r["content"][0]["text"].as_str().unwrap().contains("OPENECRAFT_MCP_ROOT"));
    assert_eq!(std::fs::read(&outside).unwrap(), before, "the file outside is not changed");
    call_tool(&mut s, "new_project", json!({}));
    let r = call_tool(&mut s, "generate_pages", json!({ "macros": outside.display().to_string() }));
    assert!(r["content"][0]["text"].as_str().unwrap().contains("OPENECRAFT_MCP_ROOT"), "{r}");
    // Folder ids of the vault are no files.
    assert!(confine(&root, "vault_browse", &params_of("vault_browse"), json!({ "folder": "17" }).as_object().unwrap()).is_ok());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&elsewhere);
}

/// Whether a text parameter is a file is decided: its declaration says so, a list of one tool has it, or its name and its
/// help agree. A new parameter that is called like a file without speaking of one, or the other way round, needs
/// `Param::file` or `Param::no_file`: the second only when the tool never opens the text as a path.
#[test]
fn every_file_parameter_is_decided() {
    const WORDS: [&str; 5] = ["file", "files", "folder", "folders", "directory"];
    // `(.net)`, `.json`: the ending of a file.
    let ending = |w: &str| w.trim_start_matches('(').strip_prefix('.').is_some_and(|e| e.starts_with(|c: char| c.is_ascii_alphabetic()));
    let s = session();
    let mut undecided = Vec::new();
    for tool in tools::entries(&s) {
        for p in tool.params().iter().filter(|p| p.kind == openecraft_api::Kind::Str) {
            let name = p.name.as_ref();
            let one_tool = TOOL_PATH_PARAMS.contains(&(tool.name(), name)) || TOOL_PATHS.contains(&(tool.name(), name));
            if p.file.is_some() || p.values.is_some() || one_tool {
                continue;
            }
            let named = PATH_PARAMS.contains(&name) || PATH_LIST_PARAMS.contains(&name);
            let help = p.help.to_lowercase();
            let speaks = name.split('_').chain(help.split(|c: char| !c.is_alphanumeric())).any(|w| WORDS.contains(&w)) || help.split_whitespace().any(ending);
            if named != speaks {
                undecided.push(format!("{} --{name} ({})", tool.name(), p.help));
            }
        }
    }
    assert!(undecided.is_empty(), "declare these with Param::file or Param::no_file:\n{}", undecided.join("\n"));
    // The guard sees the arguments before a renamed parameter gets its current name: none of them is a file.
    for (command, old, new) in openecraft_api::builtin::RENAMED_PARAMS {
        let params = tools::params_of(&s.plugins, command);
        for name in [old, new] {
            assert!(path_values(command, &params, json!({ *name: "a.oec" }).as_object().unwrap()).is_empty(), "{command} --{name}");
        }
    }
}

/// A plugin with a command of this name.
struct Named(&'static str);

impl openecraft_api::Plugin for Named {
    fn info(&self) -> openecraft_api::Info {
        openecraft_api::Info { id: "named".into(), name: "Named".into(), version: "1".into(), description: "".into() }
    }

    fn register(&self, reg: &mut openecraft_api::Registry) -> Result<(), String> {
        reg.command(self.0, "Not the tool", vec![], |_, _| Ok(Value::Null));
        Ok(())
    }
}

struct Drawer;

impl openecraft_api::Plugin for Drawer {
    fn info(&self) -> openecraft_api::Info {
        openecraft_api::Info { id: "drawer".into(), name: "Drawer".into(), version: "1".into(), description: "".into() }
    }

    fn register(&self, reg: &mut openecraft_api::Registry) -> Result<(), String> {
        // As an external plugin describes them.
        let params: Vec<Param> = serde_json::from_value(json!([
            { "name": "target", "kind": "str", "required": false },
            { "name": "base", "kind": "str", "required": false, "file": false },
            { "name": "sketch", "kind": "str", "required": false, "file": true }
        ]))
        .unwrap();
        reg.command("draw_it", "Answers what it got", params, |_, a| Ok(Value::Object(a.0.clone())));
        Ok(())
    }
}

#[test]
fn an_external_plugin_is_confined_unless_it_declares_a_text() {
    let root = crate::testing::temp_dir("mcp-external");
    let mut s = session();
    s.mcp_root = Some(root.clone());
    s.plugins.add(&Drawer, openecraft_api::Origin::External(root.clone())).unwrap();
    assert_eq!(call_tool(&mut s, "new_project", json!({}))["isError"], false);
    let r = text(&call_tool(&mut s, "draw_it", json!({ "target": "a.txt", "base": "holder", "sketch": "b.txt" })));
    assert_eq!(r["target"], json!(root.join("a.txt").display().to_string()), "undeclared: by its name");
    assert_eq!(r["base"], "holder");
    assert_eq!(r["sketch"], json!(root.join("b.txt").display().to_string()));
    for name in ["target", "sketch"] {
        let r = call_tool(&mut s, "draw_it", json!({ name: "../b.txt" }));
        assert_eq!(r["structuredContent"]["code"], "refused", "{name}: {r}");
    }
    // It cannot take the name of a tool of the server and loosen its declaration.
    for tool in ["save_project", "add_page", "set_library_master"] {
        assert!(s.plugins.add(&Named(tool), openecraft_api::Origin::External(root.clone())).is_err(), "{tool}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// Every listed tool, following the cursor of `tools/list`.
fn all_tools(s: &mut Session) -> Vec<Value> {
    let mut tools = Vec::new();
    let mut cursor = None;
    loop {
        let params = cursor.take().map_or_else(|| json!({}), |c: String| json!({ "cursor": c }));
        let r = handle(s, &request(1, "tools/list", params)).unwrap();
        tools.extend(r["result"]["tools"].as_array().unwrap().iter().cloned());
        match r["result"]["nextCursor"].as_str() {
            Some(next) => cursor = Some(next.to_string()),
            None => return tools,
        }
    }
}

fn names(s: &mut Session) -> Vec<String> {
    let mut names = Vec::new();
    let mut cursor = None;
    loop {
        let params = cursor.take().map_or_else(|| json!({}), |c: String| json!({ "cursor": c }));
        let r = handle(s, &request(1, "tools/list", params)).unwrap();
        names.extend(r["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()));
        match r["result"]["nextCursor"].as_str() {
            Some(next) => cursor = Some(next.to_string()),
            None => return names,
        }
    }
}

fn text(result: &Value) -> Value {
    serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap_or_else(|_| result["content"][0]["text"].clone())
}

#[test]
fn the_core_tools_are_offered_and_the_others_reached_through_meta_tools() {
    let mut s = session();
    s.mcp_tools = vec!["core".into()];
    let all: Vec<String> = tools::entries(&s).iter().map(|t| t.name().to_string()).collect();
    for name in CORE {
        assert!(all.iter().any(|n| n == name), "core tool {name} does not exist");
    }
    let offered = names(&mut s);
    assert_eq!(offered.len(), CORE.len() + META.len());
    let r = handle(&mut s, &request(1, "tools/list", json!({}))).unwrap();
    assert!(r.to_string().len() < 80_000, "the list fits the context of an agent: {} bytes", r.to_string().len());
    let init = handle(&mut s, &request(2, "initialize", json!({}))).unwrap();
    assert!(init["result"]["instructions"].as_str().unwrap().contains(&format!("reach all {} tools", all.len())));

    let found = text(&call_tool(&mut s, "find_tools", json!({ "query": "cable shield" })));
    let hit = found["tools"].as_array().unwrap().iter().find(|t| t["name"] == "set_cable_shield").unwrap();
    assert_eq!(hit["offered"], false);
    assert_eq!(text(&call_tool(&mut s, "find_tools", json!({})))["total"], all.len());
    let described = text(&call_tool(&mut s, "describe_tool", json!({ "name": "set_cable_shield" })));
    assert_eq!(described["inputSchema"]["required"], json!(["cable"]));
    assert_eq!(call_tool(&mut s, "describe_tool", json!({ "name": "nope" }))["isError"], true);

    // A tool not offered: refused when called directly, run through call_tool.
    call_tool(&mut s, "new_project", json!({}));
    let r = handle(&mut s, &request(3, "tools/call", json!({ "name": "routing_rules", "arguments": {} }))).unwrap();
    assert_eq!(r["error"]["code"], -32602);
    let r = call_tool(&mut s, "call_tool", json!({ "name": "routing_rules", "arguments": {} }));
    assert_eq!(r["isError"], false, "{r}");
    assert!(text(&r).is_object());
    assert_eq!(call_tool(&mut s, "call_tool", json!({ "name": "call_tool", "arguments": {} }))["isError"], true, "no meta tool through call_tool");
    assert_eq!(call_tool(&mut s, "call_tool", json!({ "name": "nope" }))["isError"], true);

    // All tools: no meta tools.
    s.mcp_tools = vec!["*".into()];
    assert_eq!(names(&mut s).len(), all.len());
}

#[test]
fn relative_paths_are_in_the_root_folder() {
    let root = crate::testing::temp_dir("mcp-relative");
    let mut s = session();
    s.mcp_root = Some(root.clone());
    s.mcp_tools = vec!["core".into()];
    let init = handle(&mut s, &request(1, "initialize", json!({}))).unwrap();
    assert!(init["result"]["instructions"].as_str().unwrap().contains("Files: relative paths are in "));
    call_tool(&mut s, "new_project", json!({}));
    let r = call_tool(&mut s, "save_project", json!({ "path": "pump.oec" }));
    assert_eq!(r["isError"], false, "{r}");
    assert!(root.join("pump.oec").exists());
    let r = call_tool(&mut s, "open_project", json!({ "path": "pump.oec" }));
    assert_eq!(r["isError"], false, "{r}");
    let r = call_tool(&mut s, "save_project", json!({ "path": "../escaped.oec" }));
    assert_eq!(r["isError"], true);
    let message = r["content"][0]["text"].as_str().unwrap();
    assert!(message.contains("OPENECRAFT_MCP_ROOT") && !message.contains(r"\\?\"), "{message}");
    // Through call_tool as well.
    let r = call_tool(&mut s, "call_tool", json!({ "name": "save_project", "arguments": { "path": "../escaped.oec" } }));
    assert_eq!(r["isError"], true);
    assert!(!root.join("..").join("escaped.oec").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn paths_are_shown_without_the_prefix_of_windows() {
    assert_eq!(shown(Path::new(r"\\?\C:\Projects\plan.oec")), r"C:\Projects\plan.oec");
    assert_eq!(shown(Path::new(r"\\?\UNC\server\share\plan.oec")), r"\\server\share\plan.oec");
    assert_eq!(shown(Path::new("plans/pump.oec")), "plans/pump.oec");
}

#[test]
fn the_bundle_and_the_registry_entry_start_this_server() {
    let manifest: Value = serde_json::from_str(include_str!("../../../installer/mcp/manifest.json")).unwrap();
    let config = &manifest["server"]["mcp_config"];
    assert_eq!(config["args"], json!(["mcp"]));
    assert!(config["command"].as_str().unwrap().ends_with(manifest["server"]["entry_point"].as_str().unwrap()));
    // What the bundle asks the user for are the variables the server reads.
    let env = config["env"].as_object().unwrap();
    assert_eq!(env.keys().collect::<Vec<_>>(), ["OPENECRAFT_MCP_ROOT", "OPENECRAFT_MCP_TOOLS"]);
    for value in env.values() {
        let key = value.as_str().unwrap().strip_prefix("${user_config.").and_then(|v| v.strip_suffix('}')).unwrap();
        assert!(manifest["user_config"][key]["title"].is_string(), "{key}");
    }
    assert_eq!(manifest["user_config"]["project_folder"]["required"], true);
    assert_eq!(manifest["user_config"]["tools"]["default"], "", "empty: core listed, the rest through the meta tools");

    let entry: Value = serde_json::from_str(include_str!("../../../installer/mcp/server.json")).unwrap();
    assert_eq!(entry["name"], "io.github.nilres/openecraft");
    assert_eq!(entry["description"], manifest["description"]);
    // The registry refuses a longer description.
    assert!(entry["description"].as_str().unwrap().chars().count() <= 100);
}

#[test]
fn tools_have_a_title_and_annotations() {
    let mut s = session();
    let listed = all_tools(&mut s);
    for t in &listed {
        let (name, a) = (t["name"].as_str().unwrap(), &t["annotations"]);
        assert!(t["title"].as_str().is_some_and(|title| !title.is_empty() && a["title"] == title), "{name}");
        assert!(["readOnlyHint", "destructiveHint", "idempotentHint", "openWorldHint"].iter().all(|k| a[*k].is_boolean()), "{name}");
        assert!(!(a["readOnlyHint"] == true && a["destructiveHint"] == true), "{name}");
    }
    let hints = |name: &str| {
        let t = listed.iter().find(|t| t["name"] == name).unwrap_or_else(|| panic!("{name}"));
        let a = &t["annotations"];
        (t["title"].as_str().unwrap().to_string(), a["readOnlyHint"] == true, a["destructiveHint"] == true, a["openWorldHint"] == true)
    };
    assert_eq!(hints("list_pages"), ("List pages".to_string(), true, false, false));
    assert_eq!(hints("check"), ("Check".to_string(), true, false, false));
    assert_eq!(hints("delete_items"), ("Delete items".to_string(), false, true, false));
    assert_eq!(hints("replay_conflicts"), ("Replay conflicts".to_string(), true, false, false));
    assert_eq!(hints("take_replayed"), ("Take replayed".to_string(), false, true, false));
    // A report can be written to a file.
    assert_eq!(hints("report"), ("Report".to_string(), false, true, false));
    // The parts server is beyond the project and its files.
    assert_eq!(hints("parts_search"), ("Parts search".to_string(), true, false, true));
    assert_eq!(hints("assign_part"), ("Assign part".to_string(), false, true, true));

    // The meta tools too; describe_tool shows the annotations of a tool not offered.
    s.mcp_tools = vec!["core".into()];
    let listed = handle(&mut s, &request(2, "tools/list", json!({}))).unwrap()["result"]["tools"].clone();
    let meta = |name: &str| listed.as_array().unwrap().iter().find(|t| t["name"] == name).unwrap()["annotations"].clone();
    assert_eq!((meta("find_tools")["readOnlyHint"].clone(), meta("find_tools")["openWorldHint"].clone()), (json!(true), json!(false)));
    assert_eq!((meta("call_tool")["destructiveHint"].clone(), meta("call_tool")["openWorldHint"].clone()), (json!(true), json!(true)));
    let r = call_tool(&mut s, "describe_tool", json!({ "name": "check_panel" }));
    let described: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!((described["title"].as_str(), described["annotations"]["readOnlyHint"].as_bool()), (Some("Check panel"), Some(true)));
}

fn response(status: u16, body: Value) -> openecraft_client::ehttp::Response {
    let bytes = if body.is_null() { Vec::new() } else { body.to_string().into_bytes() };
    openecraft_client::ehttp::Response { url: String::new(), ok: status < 300, status, status_text: "Status".into(), headers: Default::default(), bytes }
}

#[test]
fn attach_passes_the_messages_on_to_the_editor() {
    let input = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    ]
    .map(|m| m.to_string())
    .join("\n");
    let mut out = Vec::new();
    attach("http://127.0.0.1:9/mcp", "tok", input.as_bytes(), &mut out, |r| {
        assert_eq!(r.headers.get("Authorization"), Some("Bearer tok"));
        let msg: Value = serde_json::from_slice(&r.body).unwrap();
        Ok(match msg.get("id").and_then(Value::as_u64) {
            Some(1) => response(200, json!({ "jsonrpc": "2.0", "id": 1, "result": {} })),
            Some(_) => response(401, Value::Null),
            None => response(202, Value::Null),
        })
    })
    .unwrap();
    let lines: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 2, "the notification gets no answer");
    assert_eq!(lines[0]["id"], 1);
    assert_eq!((lines[1]["id"].clone(), lines[1]["error"]["code"].clone()), (json!(2), json!(-32000)));
    assert!(editor_from(Some("http://127.0.0.1:9/mcp"), Some("t")).is_ok());
}

/// The request of `attach` over real HTTP: the endpoint refuses a repeated header (#1580).
#[test]
fn attach_reaches_the_endpoint_of_the_editor() {
    let endpoint = openecraft_assistant::endpoint::Endpoint::start(0, "tok".into(), std::sync::Arc::new(|| {})).unwrap();
    let url = endpoint.url();
    let input = [
        request(1, "initialize", json!({ "protocolVersion": mcp::PROTOCOL_VERSION })),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        // Larger than the buffers of the connection.
        request(2, "tools/call", json!({ "name": "check", "arguments": { "text": "x".repeat(200 << 10) } })),
    ]
    .map(|m| m.to_string())
    .join("\n");
    let attached = std::thread::spawn(move || {
        let mut out = Vec::new();
        attach(&url, "tok", input.as_bytes(), &mut out, |r| {
            let mut names: Vec<String> = r.headers.headers.iter().map(|(k, _)| k.to_ascii_lowercase()).collect();
            names.sort();
            assert!(names.windows(2).all(|w| w[0] != w[1]), "{names:?}");
            crate::parts_server::Transport::fetch(&crate::parts_server::Http, &r)
        })
        .unwrap();
        String::from_utf8(out).unwrap()
    });
    let mut methods = Vec::new();
    while !attached.is_finished() {
        for incoming in endpoint.poll() {
            methods.push(mcp::method(&incoming.message).unwrap_or_default().to_string());
            let reply = incoming
                .message
                .get("id")
                .map(|id| json!({ "jsonrpc": "2.0", "id": id, "result": { "protocolVersion": mcp::PROTOCOL_VERSION } }));
            incoming.answer(reply);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let lines: Vec<Value> = attached.join().unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(methods, ["initialize", "notifications/initialized", "tools/call"]);
    assert_eq!(lines.len(), 2, "{lines:?}");
    for (line, id) in lines.iter().zip([1, 2]) {
        assert_eq!((&line["id"], line["result"].is_object()), (&json!(id), true), "{line}");
    }
}

#[test]
fn attach_gives_a_refusal_without_an_id_the_id_of_the_request() {
    let input = [request(1, "ping", json!({})), json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), request(2, "ping", json!({}))]
        .map(|m| m.to_string())
        .join("\n");
    let mut out = Vec::new();
    attach("http://127.0.0.1:9/mcp", "tok", input.as_bytes(), &mut out, |r| {
        let msg: Value = serde_json::from_slice(&r.body).unwrap();
        let id = if msg["id"] == 2 { json!(2) } else { Value::Null };
        Ok(response(400, mcp::error(id, -32600, "refused")))
    })
    .unwrap();
    let lines: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines, [mcp::error(json!(1), -32600, "refused"), mcp::error(json!(2), -32600, "refused")]);
}

#[test]
fn the_git_revision_of_a_clash_is_no_path() {
    let root = crate::testing::temp_dir("mcp-revision");
    let mut args = json!({ "theirs": "origin/main" });
    anchor(&root, "resolve_client_clash", &params_of("resolve_client_clash"), args.as_object_mut().unwrap());
    assert_eq!(args["theirs"], json!("origin/main"));
    assert!(confine(&root, "resolve_client_clash", &params_of("resolve_client_clash"), args.as_object().unwrap()).is_ok());
    let mut args = json!({ "theirs": "origin/main", "ours": "feature/x", "path": "P" });
    anchor(&root, "merge_check", &params_of("merge_check"), args.as_object_mut().unwrap());
    assert_eq!(args, json!({ "theirs": "origin/main", "ours": "feature/x", "path": root.join("P").display().to_string() }));
    // The file of the merge driver is one.
    let mut args = json!({ "theirs": "theirs.json" });
    anchor(&root, "merge_project_file", &params_of("merge_project_file"), args.as_object_mut().unwrap());
    assert_eq!(args["theirs"], json!(root.join("theirs.json").display().to_string()));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_source_of_a_library_sync_stays_in_the_root_folder() {
    let root = crate::testing::temp_dir("mcp-sync-source");
    let elsewhere = crate::testing::temp_dir("mcp-sync-elsewhere");
    let mut s = session();
    s.mcp_root = Some(root.clone());
    call_tool(&mut s, "new_project", json!({}));
    let r = call_tool(&mut s, "sync_library", json!({ "source": elsewhere.display().to_string(), "dry_run": true }));
    assert_eq!(r["isError"], true, "{r}");
    assert!(r["content"][0]["text"].as_str().unwrap().contains("OPENECRAFT_MCP_ROOT"), "{r}");
    // A relative source is in the root folder.
    let mut args = json!({ "source": "Company.oecproj" });
    anchor(&root, "sync_library", &params_of("sync_library"), args.as_object_mut().unwrap());
    assert_eq!(args["source"], json!(root.join("Company.oecproj").display().to_string()));
    // The source of another tool is no path (the device tag of a power supply).
    let mut args = json!({ "source": "T1" });
    anchor(&root, "inspection_report", &params_of("inspection_report"), args.as_object_mut().unwrap());
    assert_eq!(args["source"], json!("T1"));
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&elsewhere);
}

/// Links the folder `link` to `target`: a junction on Windows, which needs no right.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(target).output().unwrap().status.success());
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[test]
fn a_linked_drawing_outside_the_root_folder_is_refused_and_the_others_are_reloaded() {
    let base = crate::testing::temp_dir("mcp-linked-drawings").canonicalize().unwrap();
    let (root, elsewhere) = (base.join("root"), base.join("elsewhere"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    link_folder(&elsewhere, &root.join("linked"));
    let text = |p: &Path| p.display().to_string();
    let (inside, outside, project) = (root.join("inside.dxf"), elsewhere.join("outside.dxf"), root.join("plant.oec"));
    let mut s = session();
    let ok = |s: &mut Session, name: &str, args: Value| {
        let r = call_tool(s, name, args);
        assert_eq!(r["isError"], false, "{name}: {r}");
        r["structuredContent"].clone()
    };
    ok(&mut s, "new_project", json!({ "demo": true }));
    ok(&mut s, "save_project", json!({ "path": text(&project) }));
    for file in [&inside, &outside] {
        ok(&mut s, "export", json!({ "format": "dxf", "page": "2", "path": text(file) }));
    }
    for (name, file) in [("in", &inside), ("out", &outside), ("up", &outside), ("junction", &outside)] {
        ok(&mut s, "add_reference_drawing", json!({ "path": text(file), "page": "1", "name": name }));
    }
    // One through `..` out of the folder, one through a link in it.
    s.edit("", |prj| {
        for page in &mut prj.pages {
            for r in page.graphics_mut().ref_drawings_mut() {
                match r.name.as_str() {
                    "up" => r.path = "../elsewhere/outside.dxf".into(),
                    "junction" => r.path = "linked/outside.dxf".into(),
                    _ => {}
                }
            }
        }
    })
    .unwrap();
    ok(&mut s, "save_project", json!({}));
    for file in [&inside, &outside] {
        ok(&mut s, "export", json!({ "format": "dxf", "page": "3", "path": text(file) }));
    }
    // Without a root every link is read.
    let script = json!({ "files": text(&project), "steps": [{ "command": "reload_reference_drawings", "args": {} }] });
    let free = call_tool(&mut s, "run_script", script.clone()).to_string();
    assert!(!free.contains("OPENECRAFT_MCP_ROOT") && !free.contains("\"error\""), "{free}");

    s.mcp_root = Some(root.clone());
    let answers = |s: &mut Session| {
        let changed = call_tool(s, "reload_reference_drawings", json!({ "changed": true }));
        ok(s, "undo", json!({}));
        let all = call_tool(s, "reload_reference_drawings", json!({}));
        ok(s, "undo", json!({}));
        [changed, all, call_tool(s, "run_script", script.clone())].map(|r| r.to_string())
    };
    let there = answers(&mut s);
    let rows: Vec<Value> = serde_json::from_str(serde_json::from_str::<Value>(&there[0]).unwrap()["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(rows.len(), 4, "{rows:?}");
    assert!(rows[0]["elements"].is_number() && rows[0].get("error").is_none(), "{rows:?}");
    for row in &rows[1..] {
        assert_eq!(row["code"], "refused", "{row}");
        assert!(row["error"].as_str().unwrap().contains("OPENECRAFT_MCP_ROOT"), "{row}");
    }
    assert!(there[2].contains("OPENECRAFT_MCP_ROOT"), "{}", there[2]);
    // The answers do not tell whether the file is there, nor its folder.
    std::fs::remove_file(&outside).unwrap();
    assert_eq!(answers(&mut s), there);
    std::fs::remove_dir_all(&elsewhere).unwrap();
    assert_eq!(answers(&mut s), there);
    let _ = std::fs::remove_dir_all(&base);
}

/// The master library is a folder the project names: a sync without a source, an import scheme and an export profile the
/// project lacks are read from it.
#[test]
fn the_company_library_of_the_project_stays_in_the_root_folder() {
    let base = crate::testing::temp_dir("mcp-company-library").canonicalize().unwrap();
    let (root, company) = (base.join("root"), base.join("company"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&company).unwrap();
    let file = root.join("erp.csv");
    std::fs::write(&file, "Kennzeichen;Artikel\nK91;3RT2015\n").unwrap();
    let mut s = session();
    for (name, args) in [
        ("new_project", json!({})),
        ("set_import_scheme", json!({ "scheme": { "name": "ERP", "system": "erp", "key": { "column": "Kennzeichen", "convert": "prefix:-" } } })),
        ("set_export_profile", json!({ "profile": { "name": "Wires", "exporter": "wire_list" } })),
        ("save_project", json!({ "path": company.join("company.oecproj").display().to_string() })),
        ("new_project", json!({ "demo": true })),
        ("set_library_master", json!({ "folder": company.display().to_string() })),
    ] {
        let r = call_tool(&mut s, name, args);
        assert_eq!(r["isError"], false, "{name}: {r}");
    }
    let calls = [
        ("sync_library", json!({ "dry_run": true })),
        ("import_into", json!({ "path": file.display().to_string(), "scheme": "ERP" })),
        ("export", json!({ "profile": "Wires" })),
    ];
    // Without a root, and with one that holds the library too, it is read.
    for allowed in [None, Some(base.clone())] {
        s.mcp_root = allowed;
        for (name, args) in &calls {
            let r = call_tool(&mut s, name, args.clone());
            assert_eq!(r["isError"], false, "{name}: {r}");
        }
    }
    s.mcp_root = Some(root.clone());
    let answers = |s: &mut Session| calls.clone().map(|(name, args)| call_tool(s, name, args));
    let there = answers(&mut s);
    for r in &there {
        assert_eq!((&r["isError"], &r["structuredContent"]["code"]), (&json!(true), &json!("refused")), "{r}");
        assert!(r["content"][0]["text"].as_str().unwrap().contains("OPENECRAFT_MCP_ROOT"), "{r}");
    }
    std::fs::remove_dir_all(&company).unwrap();
    assert_eq!(answers(&mut s), there);
    // What the project has itself needs no library.
    assert_eq!(call_tool(&mut s, "set_export_profile", json!({ "profile": { "name": "Wires", "exporter": "wire_list" } }))["isError"], false);
    assert_eq!(call_tool(&mut s, "export", json!({ "profile": "Wires" }))["isError"], false);
    let _ = std::fs::remove_dir_all(&base);
}

/// A library folder in the root folder with a link out of it, at every level a sync or the company library reads.
#[test]
fn a_link_in_a_library_folder_does_not_lead_out_of_the_root_folder() {
    let base = crate::testing::temp_dir("mcp-library-links").canonicalize().unwrap();
    let (root, elsewhere) = (base.join("root"), base.join("elsewhere"));
    let company = root.join("company");
    std::fs::create_dir_all(&company).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    let text = |p: &Path| p.display().to_string();
    let file = root.join("erp.csv");
    std::fs::write(&file, "Kennzeichen;Artikel\nK91;3RT2015\n").unwrap();
    let mut s = session();
    s.mcp_root = Some(root.clone());
    let manifest = company.join("company.oecproj");
    for (name, args) in [
        ("new_project", json!({})),
        ("set_import_scheme", json!({ "scheme": { "name": "ERP", "system": "erp", "key": { "column": "Kennzeichen", "convert": "prefix:-" } } })),
        ("set_export_profile", json!({ "profile": { "name": "Wires", "exporter": "wire_list" } })),
        ("save_project", json!({ "path": text(&manifest) })),
        ("new_project", json!({ "demo": true })),
        ("set_library_master", json!({ "folder": text(&company) })),
    ] {
        let r = call_tool(&mut s, name, args);
        assert_eq!(r["isError"], false, "{name}: {r}");
    }
    std::fs::create_dir_all(company.join("history/client")).unwrap();
    let calls = [
        ("sync_library", json!({ "dry_run": true })),
        ("sync_library", json!({ "source": text(&company), "dry_run": true })),
        ("sync_library", json!({ "source": text(&manifest), "dry_run": true })),
        ("import_into", json!({ "path": text(&file), "scheme": "ERP" })),
        ("export", json!({ "profile": "Wires" })),
    ];
    let answers = |s: &mut Session| calls.clone().map(|(name, args)| call_tool(s, name, args));
    let read = answers(&mut s);
    assert!(read.iter().all(|r| r["isError"] == false), "{read:?}");
    // A link that stays in the project folder is followed.
    let (library, shared) = (company.join("library"), company.join("shared"));
    std::fs::rename(&library, &shared).unwrap();
    link_folder(&shared, &library);
    assert!(answers(&mut s).iter().all(|r| r["isError"] == false));
    std::fs::remove_file(&library).or_else(|_| std::fs::remove_dir(&library)).unwrap();
    std::fs::rename(&shared, &library).unwrap();

    for at in ["library", "library/general", "library/general/export_profile", "history", "history/client"] {
        let (link, target) = (company.join(at), elsewhere.join("target"));
        std::fs::rename(&link, &target).unwrap();
        link_folder(&target, &link);
        let there = answers(&mut s);
        for r in &there {
            assert_eq!((&r["isError"], &r["structuredContent"]["code"]), (&json!(true), &json!("refused")), "{at}: {r}");
        }
        // The answers do not tell whether the target is there.
        let away = elsewhere.join("away");
        std::fs::rename(&target, &away).unwrap();
        assert_eq!(answers(&mut s), there, "{at}");
        std::fs::remove_file(&link).or_else(|_| std::fs::remove_dir(&link)).unwrap();
        std::fs::rename(&away, &link).unwrap();
    }
    assert_eq!(answers(&mut s), read);
    let _ = std::fs::remove_dir_all(&base);
}

/// A tool that looks for the projects of a folder finds none through a link out of the root.
#[test]
fn the_projects_behind_a_link_out_of_the_root_folder_are_not_found() {
    let base = crate::testing::temp_dir("mcp-linked-projects").canonicalize().unwrap();
    let (root, elsewhere) = (base.join("root"), base.join("elsewhere"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    let json = openecraft_core::sample::demo_project().to_json();
    std::fs::write(root.join("mine.oec"), &json).unwrap();
    std::fs::write(elsewhere.join("theirs.oec"), &json).unwrap();
    link_folder(&elsewhere, &root.join("linked"));
    let folder = root.display().to_string();
    let found = |s: &mut Session| crate::testing::run(s, "index_projects", json!({ "folder": folder })).unwrap()["total"].clone();
    let mut s = session();
    assert_eq!(found(&mut s), 2, "the command line follows it");
    s.mcp_root = Some(root.clone());
    assert_eq!(found(&mut s), 1);
    let all = json!({ "folder": folder, "steps": [{ "command": "set_project_info", "args": { "company": "Changed" } }] });
    let _ = crate::testing::run(&mut s, "run_script", all);
    assert_eq!(std::fs::read_to_string(elsewhere.join("theirs.oec")).unwrap(), json, "nor is one changed");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_link_whose_target_is_missing_leads_out_of_the_root_folder_too() {
    let base = crate::testing::temp_dir("mcp-dangling-link").canonicalize().unwrap();
    let (root, elsewhere) = (base.join("root"), base.join("elsewhere"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    link_folder(&elsewhere, &root.join("linked"));
    let refused = || in_root(Some(&root), &root.join("linked/new/x.oec")).unwrap_err();
    let there = refused();
    std::fs::remove_dir(&elsewhere).unwrap();
    assert_eq!(refused(), there);
    assert_eq!(openecraft_api::kind_of(&there).code(), "refused");
    assert!(in_root(Some(&root), &root.join("new/x.oec")).is_ok());
    assert!(in_root(None, &elsewhere).is_ok());
    // `..` goes up from where a link leads, but on Windows, which takes it out of the text first.
    assert_eq!(in_root(Some(&root), &root.join("linked/../x.oec")).is_ok(), cfg!(windows));
    let _ = std::fs::remove_dir_all(&base);
}

/// Another computer is not asked: resolving the path would already sign in there.
#[cfg(windows)]
#[test]
fn a_network_share_or_device_is_refused_without_a_look() {
    let root = Path::new(r"C:\projects");
    for path in [r"\\host\share\x.dxf", "//host/share/x.dxf", r"\\?\UNC\host\share\x.dxf", r"\\.\pipe\x"] {
        assert!(!on_known_volume(root, Path::new(path)), "{path}");
        assert!(in_root(Some(root), Path::new(path)).is_err(), "{path}");
    }
    assert!(on_known_volume(Path::new(r"\\?\UNC\Host\share\plant"), Path::new(r"\\host\Share\x.dxf")));
    assert!(on_known_volume(root, Path::new(r"\\?\C:\projects\x.dxf")));
}

/// The MCP tool `check` takes the scope and the scheme of a run (roadmap F15.3).
#[test]
fn the_check_tool_runs_on_a_scope_with_a_scheme() {
    let mut s = session();
    assert_eq!(call_tool(&mut s, "new_project", json!({ "demo": true }))["isError"], false);
    let check = all_tools(&mut s).into_iter().find(|t| t["name"] == "check").unwrap();
    for p in ["pages", "structure", "device", "ids", "entire_project", "completed_only", "scheme"] {
        assert!(check["inputSchema"]["properties"].get(p).is_some(), "{p}");
    }
    let page = s.project().unwrap().pages[0].name.clone();
    let r = call_tool(&mut s, "check", json!({ "pages": page, "completed_only": true, "scheme": "{\"disabled\": []}" }));
    assert_eq!(r["isError"], false, "{r}");
    let r = call_tool(&mut s, "check", json!({ "pages": "no such page" }));
    assert_eq!(r["isError"], true);
}

/// Whether the files a call names lie in `root`.
fn confine(root: &Path, tool: &str, params: &[Param], args: &Map<String, Value>) -> Result<(), String> {
    path_values(tool, params, args).into_iter().try_for_each(|(_, path)| in_root(Some(root), Path::new(path)))
}

/// The check scheme of `check` is a file confined to the root folder unless it is the scheme's JSON.
#[test]
fn the_check_scheme_file_is_confined() {
    let root = std::env::temp_dir().join(format!("oec-mcp-scheme-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let outside = std::env::temp_dir().join("oec-scheme-elsewhere.json");
    let args = |v: Value| v.as_object().unwrap().clone();
    assert!(confine(&root, "check", &params_of("check"), &args(json!({ "scheme": outside.display().to_string() }))).is_err());
    assert!(confine(&root, "check", &params_of("check"), &args(json!({ "scheme": "{\"disabled\": []}" }))).is_ok());
    assert!(confine(&root, "report", &params_of("report"), &args(json!({ "scheme": outside.display().to_string() }))).is_ok(), "a report scheme is a name");
    let _ = std::fs::remove_dir_all(&root);
}

/// A check scheme of the open project is a name, not a file of the root folder (F15.2).
#[test]
fn a_check_scheme_of_the_project_is_no_file() {
    let root = std::env::temp_dir().join(format!("oec-mcp-named-scheme-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut s = session();
    s.mcp_root = Some(root.clone());
    assert_eq!(call_tool(&mut s, "new_project", json!({ "demo": true }))["isError"], false);
    assert_eq!(call_tool(&mut s, "define_check_scheme", json!({ "name": "strict" }))["isError"], false);
    let mut named = json!({ "scheme": "strict" }).as_object().unwrap().clone();
    confine_call(&Limits { root: Some(root.clone()), ..Default::default() }, s.project().ok(), "check", &params_of("check"), &mut named).unwrap();
    assert_eq!(named["scheme"], "strict", "not anchored in the root folder");
    let r = call_tool(&mut s, "check", json!({ "scheme": "strict" }));
    assert_eq!(r["isError"], false, "{r}");
    let r = call_tool(&mut s, "check", json!({ "scheme": "lax" }));
    assert_eq!(r["isError"], true, "{r}");
    assert!(r["content"][0]["text"].as_str().unwrap().contains("lax"), "{r}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn bad_lines_do_not_kill_the_stdio_server() {
    let mut s = session();
    let mut input = Vec::new();
    input.extend_from_slice(b"\xff\xfe not utf-8\n");
    input.extend_from_slice(&vec![b'x'; MAX_LINE + 1]);
    input.push(b'\n');
    input.extend_from_slice(request(9, "ping", json!({})).to_string().as_bytes());
    input.push(b'\n');
    let mut out = Vec::new();
    serve(&mut s, std::io::Cursor::new(input), &mut out).unwrap();
    let replies: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(replies.len(), 3, "{replies:?}");
    assert_eq!(replies[0]["error"]["code"], -32700);
    assert_eq!(replies[1]["error"]["code"], -32700);
    assert_eq!(replies[2]["id"], 9);
}

#[test]
fn describe_tool_includes_typescript_signature_with_enum_values() {
    let mut s = session();
    s.mcp_tools = vec!["core".into()];
    let r = call_tool(&mut s, "describe_tool", json!({ "name": "set_jumper_kind" }));
    assert_eq!(r["isError"], false, "{r}");
    let sig = r["structuredContent"]["tsSignature"].as_str().expect("tsSignature present");
    assert!(sig.contains(r#"kind: "plug_in" | "saddle" | "wire" | "busbar";"#), "{sig}");
}

#[test]
fn mcp_run_code_applies_dry_runs_and_enforces_allowlist() {
    let mut s = session();
    let r = call_tool(&mut s, "new_project", json!({ "name": "CodeMode" }));
    assert_eq!(r["isError"], false, "{r}");

    let dry = call_tool(
        &mut s,
        "run_code",
        json!({
            "code": "oec.add_strip({ strip: '-X1' }); oec.add_spare_terminal({ strip: '-X1' }); ({ ok: true })",
            "dry_run": true
        }),
    );
    assert_eq!(dry["isError"], false, "{dry}");
    assert_eq!(dry["structuredContent"]["dry_run"], true);
    assert_eq!(dry["structuredContent"]["applied"], false);
    assert!(dry["structuredContent"]["changes_count"].as_u64().unwrap() > 0);
    let strips_after_dry = call_tool(&mut s, "list_strips", json!({}));
    assert_eq!(strips_after_dry["structuredContent"]["result"].as_array().unwrap().len(), 0);

    let applied = call_tool(
        &mut s,
        "run_code",
        json!({
            "code": "oec.add_strip({ strip: '-X1' }); for (let i = 0; i < 5; i++) oec.add_spare_terminal({ strip: '-X1' }); oec.get_strip({ strip: '-X1' }).terminals.length"
        }),
    );
    assert_eq!(applied["isError"], false, "{applied}");
    assert_eq!(applied["structuredContent"]["applied"], true);
    assert_eq!(applied["structuredContent"]["result"], 5);

    let undone = call_tool(&mut s, "undo", json!({}));
    assert_eq!(undone["isError"], false, "{undone}");
    let strips_after_undo = call_tool(&mut s, "list_strips", json!({}));
    assert_eq!(strips_after_undo["structuredContent"]["result"].as_array().unwrap().len(), 0);

    s.mcp_tools = vec!["run_code".into(), "add_strip".into()];
    s.mcp_tools_restricted = true;
    let refused = call_tool(
        &mut s,
        "run_code",
        json!({ "code": "oec.add_strip({ strip: '-X2' }); oec.add_spare_terminal({ strip: '-X2' });" }),
    );
    assert_eq!(refused["isError"], true, "{refused}");
    assert_eq!(refused["structuredContent"]["code"], "refused", "{refused}");
}

/// Inside `run_code` a check scheme of the open project is a name as well, not a file of the root folder.
#[test]
fn run_code_takes_a_check_scheme_of_the_project_as_a_name() {
    let root = std::env::temp_dir().join(format!("oec-mcp-code-scheme-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut s = session();
    s.mcp_root = Some(root.clone());
    assert_eq!(call_tool(&mut s, "new_project", json!({ "demo": true }))["isError"], false);
    assert_eq!(call_tool(&mut s, "define_check_scheme", json!({ "name": "strict" }))["isError"], false);
    let r = call_tool(&mut s, "run_code", json!({ "code": "oec.check({ scheme: 'strict' }); 1" }));
    assert_eq!(r["isError"], false, "{r}");
    let _ = std::fs::remove_dir_all(&root);
}

/// The boundary of `OPENECRAFT_MCP_BRANCH` holds for the calls of a client, not only for the function behind it.
#[test]
fn the_calls_of_an_agent_kept_on_a_branch_never_reach_the_project() {
    let mut s = session();
    let manifest = crate::testing::temp_dir("mcp-branch").join("plant").join("plant.oecproj");
    let r = call_tool(&mut s, "new_project", json!({ "demo": true, "path": manifest.to_str().unwrap() }));
    assert_eq!(r["isError"], false, "{r}");
    let stored = || crate::session::read_project(&manifest).unwrap().0;
    let before = stored();
    s.mcp_branch = Some("agent".into());
    let r = call_tool(&mut s, "set_page", json!({ "page": before.pages[0].name, "description": "Agent" }));
    assert_eq!(r["isError"], false, "{r}");
    assert!(stored() == before, "the edit went to the branch");
    let branches = openecraft_core::branch::Branches::new(openecraft_core::fsys::native(), manifest.parent().unwrap());
    assert_eq!(branches.open("agent").unwrap().branch.project().unwrap().pages[0].description, "Agent");
    for (tool, args) in [
        ("branch_merge", json!({ "name": "agent" })),
        ("branch_switch", json!({})),
        ("branch_discard", json!({ "name": "agent" })),
        ("run_script", json!({ "steps": [{ "command": "branch_merge", "args": { "name": "agent" } }] })),
        ("call_tool", json!({ "name": "branch_merge", "arguments": { "name": "agent" } })),
    ] {
        // The core tools listed, the others only through `call_tool`; else every tool is called by its name.
        s.mcp_tools = if tool == "call_tool" { vec!["core".into()] } else { Vec::new() };
        let r = call_tool(&mut s, tool, args);
        assert_eq!(r["isError"], true, "{tool}: {r}");
        assert!(r["content"][0]["text"].as_str().unwrap().contains("OPENECRAFT_MCP_BRANCH"), "{tool}: {r}");
    }
    assert!(stored() == before && branches.exists("agent"));
}

#[test]
fn the_branch_of_an_agent_comes_from_the_variable() {
    let of = |v: &str| branch_of(Some(v.into()));
    assert_eq!((of(" agent "), of("agent")), (Some("agent".into()), Some("agent".into())));
    assert_eq!((of(""), of("  "), branch_of(None)), (None, None, None));
    // A value that is not UTF-8 is no valid name, but it does not leave the agent on the project.
    #[cfg(windows)]
    let broken: std::ffi::OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0x61, 0xD800]);
    #[cfg(not(windows))]
    let broken: std::ffi::OsString = std::os::unix::ffi::OsStringExt::from_vec(vec![0x61, 0xFF]);
    assert!(branch_of(Some(broken)).is_some_and(|b| !openecraft_core::branch::valid_name(&b)));
}

/// What a stored script calls is known only while it runs: the folder and the tools of the server hold for its commands.
#[test]
fn a_stored_script_stays_inside_the_limits_of_the_server() {
    let root = std::env::temp_dir().join(format!("oec-mcp-script-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut s = session();
    s.mcp_root = Some(root.clone());
    let define = |name: &str, step: Value| json!({ "definition": { "name": name, "params": [{ "name": "at", "kind": "str", "help": "" }], "steps": [step] } });
    assert_eq!(call_tool(&mut s, "new_project", json!({}))["isError"], false);
    let r = call_tool(&mut s, "define_script", define("master", json!({ "command": "set_library_master", "args": { "folder": { "=": "at" } } })));
    assert_eq!(r["isError"], false, "{r}");
    assert!(names(&mut s).contains(&"script_master".to_string()));
    // A relative folder is in the root folder, as for a call of the command itself.
    let r = call_tool(&mut s, "script_master", json!({ "at": "library" }));
    assert_eq!(r["isError"], false, "{r}");
    let kept = s.project().unwrap().standards.masters.clone();
    assert!(format!("{kept:?}").contains(&format!("oec-mcp-script-{}", std::process::id())), "{kept:?}");
    let outside = root.parent().unwrap().join("elsewhere").display().to_string();
    let r = call_tool(&mut s, "script_master", json!({ "at": outside }));
    assert_eq!(r["isError"], true, "{r}");
    assert!(r["content"][0]["text"].as_str().unwrap().contains("OPENECRAFT_MCP_ROOT"), "{r}");
    let r = call_tool(&mut s, "batch", json!({ "steps": [{ "command": "script_master", "args": { "at": outside } }] }));
    assert!(r["content"][0]["text"].as_str().unwrap().contains("OPENECRAFT_MCP_ROOT"), "{r}");
    // A restricted offer with the script but not its command.
    s.mcp_tools = vec!["script_master".into()];
    s.mcp_tools_restricted = true;
    let r = call_tool(&mut s, "script_master", json!({ "at": "inside" }));
    assert!(r["content"][0]["text"].as_str().unwrap().contains("set_library_master is not among the tools"), "{r}");
    std::fs::remove_dir_all(&root).ok();
}

/// The author of a script names its parameters: `target` is a file of other tools, not here.
#[test]
fn a_parameter_of_a_stored_script_is_no_file_by_its_name() {
    let root = std::env::temp_dir().join(format!("oec-mcp-script-names-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut s = session();
    s.mcp_root = Some(root.clone());
    call_tool(&mut s, "new_project", json!({}));
    let page = s.project().unwrap().pages[0].name.clone();
    let step = json!({ "command": "set_page", "args": { "page": page, "description": { "=": "target" } } });
    let def = json!({ "name": "note", "params": [{ "name": "target", "kind": "str", "help": "" }], "steps": [step] });
    assert_eq!(call_tool(&mut s, "define_script", json!({ "definition": def }))["isError"], false);
    let described = |s: &mut Session| all_tools(s).into_iter().find(|t| t["name"] == "script_note").unwrap()["description"].as_str().unwrap().to_string();
    assert!(described(&mut s).contains("without a description"));
    let mut def = def;
    def["help"] = json!("Writes a note");
    assert_eq!(call_tool(&mut s, "define_script", json!({ "definition": def }))["isError"], false);
    assert!(described(&mut s).contains("its author describes it as: Writes a note"), "the words of the project are told apart from those of the server");
    for (tool, args) in [
        ("script_note", json!({ "target": "../-K1" })),
        ("batch", json!({ "steps": [{ "command": "script_note", "args": { "target": "../-K1" } }] })),
    ] {
        call_tool(&mut s, "set_page", json!({ "page": page, "description": "" }));
        let r = call_tool(&mut s, tool, args);
        assert_eq!(r["isError"], false, "{r}");
        assert_eq!(s.project().unwrap().pages[0].description, "../-K1");
    }
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn the_files_kept_from_agents_are_found_by_another_name_of_their_folder() {
    let dir = std::env::temp_dir().join(format!("oec-mcp-names-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let data = dir.join("data");
    std::fs::create_dir_all(data.join("plugins")).unwrap();
    // The second plugin folder and the answers do not exist yet.
    let limits = Limits { root: None, plugins: vec![data.join("plugins"), dir.join("more").join("plugins")], answers: vec![data.join("trusted-plugins.json"), dir.join("company").join("plugins.json")] };
    let kept = [data.join("plugins").join("new").join("plugin.json"), dir.join("more").join("plugins").join("a.oec"), data.join("trusted-plugins.json"), dir.join("company").join("plugins.json"), dir.join("company"), data.clone()];
    let free = [dir.join("plan.oec"), dir.join("more").join("plan.oec"), data.join("plan.oec"), dir.clone()];
    let mut names: Vec<fn(&Path) -> PathBuf> = vec![Path::to_path_buf];
    let network: fn(&Path) -> PathBuf = |p| PathBuf::from(format!(r"\\localhost\{}", p.display().to_string().replacen(':', "$", 1)));
    // The share of the drive is open to administrators only.
    if cfg!(windows) && network(&dir).exists() {
        names.push(network);
    }
    for name in names {
        for p in &kept {
            assert!(limits.keeps(&name(p)), "{}", name(p).display());
        }
        for p in &free {
            assert!(!limits.keeps(&name(p)), "{}", name(p).display());
        }
    }
    std::fs::write(data.join("trusted-plugins.json"), "{}").unwrap();
    std::fs::hard_link(data.join("trusted-plugins.json"), dir.join("linked.json")).unwrap();
    assert!(limits.keeps(&dir.join("linked.json")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_agent_writes_no_plugin_and_no_answer_for_one_whatever_its_root_is() {
    let dir = std::env::temp_dir().join(format!("oec-mcp-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let data = dir.join("data");
    let (plugin, linked) = (data.join("plugins").join("notes"), dir.join("work").join("linked"));
    for d in [&plugin, &linked] {
        std::fs::create_dir_all(d).unwrap();
        std::fs::write(d.join("plugin.json"), "{}").unwrap();
    }
    for root in [None, Some(dir.clone())] {
        let mut s = session();
        s.origin = openecraft_core::engine::Origin::Mcp;
        s.plugins_dir = Some(data.join("plugins"));
        s.trusted_plugins = Some(data.join("trusted-plugins.json"));
        s.company_plugins = Some(dir.join("company").join("plugins.json"));
        s.editor_plugins = Some(dir.join("roaming").join("store").join("wasm_plugins"));
        s.mcp_kept = crate::tools::plugins::kept_from_agents(&s, Some(&linked));
        s.mcp_root = root;
        call_tool(&mut s, "new_project", json!({ "template": "Machine" }));
        let mut kept = vec![dir.join("roaming").join("store").join("wasm_plugins"), dir.join("roaming").join("store"), dir.join("company").join("plugins.json"), dir.join("company"), data.join("trusted-plugins.json"), data.join("x").join("..").join("Trusted-Plugins.JSON"), plugin.join("main.oec"), data.join("plugins").join("new").join("plugin.json"), linked.join("a.oec"), data.clone()];
        if cfg!(windows) {
            kept.extend([data.join("trusted-plugins.json."), data.join("trusted-plugins.json::$DATA")]);
        }
        for path in kept {
            let path = path.display().to_string();
            let r = call_tool(&mut s, "save_project", json!({ "path": path }));
            assert!(r["content"][0]["text"].as_str().unwrap().contains("not open to AI agents"), "{path}: {r}");
            // A file by the declaration of the tool, not by the name of the parameter.
            let r = call_tool(&mut s, "import_system_dictionary", json!({ "csv": "en;de\nMotor;Motor\n", "file": path }));
            assert!(r["content"][0]["text"].as_str().unwrap().contains("not open to AI agents"), "{path}: {r}");
            let step = json!({ "command": "set_reference_drawing", "args": { "reference": "R1", "path": path } });
            let r = call_tool(&mut s, "batch", json!({ "steps": [step] }));
            assert!(r["content"][0]["text"].as_str().unwrap().contains("not open to AI agents"), "{path}: {r}");
        }
        for free in [dir.join("plan.oec"), data.join("trusted-plugins.json.oec"), dir.join("work").join("plan.oec")] {
            let r = call_tool(&mut s, "save_project", json!({ "path": free.display().to_string() }));
            assert_eq!(r["isError"], false, "{}: {r}", free.display());
        }
        // The same for a path a tool takes from the project.
        for refused in [s.may_use(&plugin.join("plugin.json")), s.may_use_library(&linked)] {
            assert!(refused.unwrap_err().contains("not open to AI agents"));
        }
        assert_eq!(s.may_use(&dir.join("work").join("a.png")), Ok(()));
        // What `run_script` lends to a project of its own keeps the limits.
        assert!(s.lend().mcp_limits().is_some_and(|l| l.answers.len() == 3 && !l.plugins.is_empty()));
    }
    assert!(!data.join("trusted-plugins.json").exists() && std::fs::read_dir(&plugin).unwrap().count() == 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Parameters of plugin commands that are called like a file of other tools arrive as the agent sent them (#1659).
#[test]
fn texts_named_like_files_arrive_as_sent() {
    let root = crate::testing::temp_dir("mcp-texts");
    let mut s = session();
    s.mcp_root = Some(root.clone());
    assert_eq!(call_tool(&mut s, "new_project", json!({ "demo": true }))["isError"], false);
    let symbol = s.project().unwrap().pages.iter().flat_map(|p| &p.symbols).next().unwrap().id;
    let calls = [
        ("arrange_symbol_text", json!({ "id": symbol, "target": "pin_labels", "settings": { "size": 3.0 } })),
        ("define_page_type", json!({ "key": "own", "name": "Own", "base": "schematic" })),
        ("place_property", json!({ "id": symbol, "key": "device.tag", "base": "centre" })),
        ("query_property", json!({ "path": "device.tag" })),
    ];
    let mut wrong = Vec::new();
    for (tool, args) in calls {
        let r = call_tool(&mut s, tool, args.clone());
        if r["isError"] != false {
            wrong.push(format!("{tool}: {r}"));
        }
        // As a step of a batch too.
        let r = call_tool(&mut s, "batch", json!({ "steps": [{ "command": tool, "args": args }] }));
        if r["isError"] != false {
            wrong.push(format!("batch of {tool}: {r}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let _ = std::fs::remove_dir_all(&root);
}

/// `file` names a file in these commands, though it is a name or an id in others.
#[test]
fn the_dictionary_and_the_links_of_reference_drawings_stay_in_the_root_folder() {
    let root = crate::testing::temp_dir("mcp-dictionary");
    let elsewhere = crate::testing::temp_dir("mcp-dictionary-elsewhere");
    let mut s = session();
    s.mcp_root = Some(root.clone());
    assert_eq!(call_tool(&mut s, "new_project", json!({ "demo": true }))["isError"], false);
    let outside = elsewhere.join("words.csv");
    let file = outside.display().to_string();
    for (tool, args) in [
        ("import_system_dictionary", json!({ "csv": "en;de\nMotor;Motor\n", "file": file })),
        ("system_dictionary", json!({ "file": file })),
        ("insert_reference_drawing", json!({ "dxf": "", "file": file })),
        ("update_reference_drawing", json!({ "reference": "R1", "dxf": "", "file": file })),
    ] {
        let r = call_tool(&mut s, tool, args);
        assert_eq!(r["structuredContent"]["code"], "refused", "{tool}: {r}");
    }
    assert!(!outside.exists());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&elsewhere);
}

#[test]
fn a_folder_around_the_plugins_does_not_open_them_to_an_agent() {
    let dir = std::env::temp_dir().join(format!("oec-mcp-around-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let plugin = dir.join("plugins").join("notes");
    std::fs::create_dir_all(&plugin).unwrap();
    let mut s = session();
    s.origin = openecraft_core::engine::Origin::Mcp;
    call_tool(&mut s, "new_project", json!({ "template": "Machine" }));
    let r = call_tool(&mut s, "save_project", json!({ "path": dir.join("plan.oec").display().to_string() }));
    assert_eq!(r["isError"], false, "{r}");
    let kept = plugin.join("kept.oec");
    std::fs::copy(dir.join("plan.oec"), &kept).unwrap();
    let before = std::fs::read(&kept).unwrap();
    s.plugins_dir = Some(dir.join("plugins"));
    s.mcp_kept = crate::tools::plugins::kept_from_agents(&s, None);
    let folder = dir.display().to_string();
    let step = json!({ "command": "set_project_info", "args": { "company": "Run" } });
    for (tool, args) in [("run_script", json!({ "folder": folder, "steps": [step] })), ("batch_project_properties", json!({ "folder": folder, "set": { "company": "Set" } }))] {
        let r = call_tool(&mut s, tool, args);
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("plan.oec") && !text.contains("kept.oec"), "{tool}: {r}");
    }
    assert_eq!(std::fs::read(&kept).unwrap(), before);
    let _ = std::fs::remove_dir_all(&dir);
}

/// #1736: a linked folder of a project folder brings nothing from outside into a session, with a root
/// folder and without one, also when the project is only read for an archive or a copy.
#[test]
fn a_project_folder_with_pages_behind_a_link_is_not_opened() {
    let root = crate::testing::temp_dir("mcp-json-links");
    let mut s = session();
    let made = crate::testing::run(&mut s, "new_project", json!({ "demo": true, "path": root.join("in").join("plant").display().to_string() })).unwrap();
    let file = std::path::PathBuf::from(made["file"].as_str().unwrap());
    let (pages, outside) = (file.parent().unwrap().join("pages"), root.join("outside"));
    let mut s = session();
    std::fs::rename(&pages, &outside).unwrap();
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&pages).arg(&outside).output().unwrap().status.success());
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &pages).unwrap();
    let path = file.display().to_string();
    for root in [Some(root.join("in")), None] {
        s.mcp_root = root.clone();
        let output = file.with_file_name("out.oecz").display().to_string();
        let copies = file.with_file_name("copies").display().to_string();
        for (tool, args) in [("open_project", json!({ "path": path })), ("convert_project", json!({ "path": path, "format": "oecz", "output": output })), ("copy_project", json!({ "folder": copies, "files": path }))] {
            let r = call_tool(&mut s, tool, args);
            assert!(r["content"][0]["text"].as_str().unwrap().contains("leads out of the project folder"), "{tool}: {r}");
            // A copy of several projects names the error of each.
            assert_eq!(r["isError"], tool != "copy_project", "{tool}: {r}");
        }
        let copied = std::fs::read_dir(&copies).map_or(0, |entries| entries.count());
        assert!(s.project().is_err() && !std::path::Path::new(&output).exists() && copied == 0);
    }
    let _ = std::fs::remove_dir_all(&root);
}
