use super::super::{root, source_dirs};
use super::*;
use openecraft_api::{builtin::effect, output, Effect};

/// How each change of the editor is made by a script or an agent.
const PARITY: &str = include_str!("../command_parity.txt");

/// The most lines each state without a command may have. Lower a number when lines go; it is not to rise. It is no exact
/// count, so that two pull requests that each remove a line do not fail together once both are merged. That can leave it
/// above the lines there are: lower it to them with the next change, or the slack lets a new edit in.
const MOST: [(State, usize); 3] = [(State::Gap, 127), (State::Person, 2), (State::Follows, 17)];

/// The crates that change the open project of an application, each after those it uses. The command line and
/// `openecraft-api` are left out: what they change is a command or tool already.
const FRONT_ENDS: [&str; 6] = ["crates/openecraft-session", "crates/openecraft-canvas", "crates/openecraft-remote", "crates/openecraft-panes", "openecraft", "website"];

/// The one place that names a step it did not make: the host applies the steps of its clients under their names.
const RELAY: &str = "crates/openecraft-session/src/session/local.rs::apply: `txn . command`";

fn rust_files(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("tests.rs") && !path.ends_with("test_support.rs") {
            let name = path.strip_prefix(root()).unwrap().display().to_string().replace('\\', "/");
            out.push((name, std::fs::read_to_string(&path).unwrap()));
        }
    }
}

/// The public constants of a source that are texts or entries of a table with a name (`pub static SYNC: CtxSpec`): reading
/// only them spares parsing the crates below. A name written another way is reported by the scan as one it cannot read.
fn public_constants(text: &str) -> String {
    let named = |l: &str| (l.starts_with("pub const ") || l.starts_with("pub static ")) && ["str =", "Spec =", "Tool =", "Hosted ="].iter().any(|t| l.contains(t));
    let lines: Vec<&str> = text.lines().collect();
    let starts = lines.iter().enumerate().filter(|(_, l)| named(l)).map(|(i, _)| i);
    // The item ends at the first line that completes it.
    let item = |i: usize| (i + 1..=lines.len().min(i + 60)).filter(|&end| lines[end - 1].trim_end().ends_with(';')).map(|end| lines[i..end].join("\n")).find(|t| syn::parse_str::<syn::Item>(t).is_ok());
    starts.filter_map(item).map(|t| t + "\n").collect()
}

/// The steps and open edits of the front ends.
fn editor() -> Found {
    let mut sources = Vec::new();
    FRONT_ENDS.iter().for_each(|c| rust_files(&root().join(c).join("src"), &mut sources));
    sources.retain(|(name, _)| !name.starts_with("openecraft/src/conventions"));
    let mut others = Vec::new();
    source_dirs().iter().filter(|d| !FRONT_ENDS.iter().any(|c| **d == root().join(c).join("src"))).for_each(|d| rust_files(d, &mut others));
    others.iter_mut().for_each(|(_, text)| *text = public_constants(text));
    scan(&sources, &others).unwrap()
}

/// The commands of the registry and the tools of the command line and the MCP server that can change something.
fn commands() -> BTreeSet<String> {
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let mut names: BTreeSet<String> = plugins.commands().map(|c| c.name.to_string()).collect();
    names.extend(output::TOOLS.iter().map(|t| t.name.to_string()));
    names.extend(output::HOSTED.iter().map(|t| t.name.to_string()));
    // The tools of the command line, a crate the editor does not depend on: `Tool { name: "…"`, or `Tool { name: SYNC.name`
    // with the constant in `openecraft-api`, or a text constant of the model (`name: held::BRANCH_UPDATE`).
    let (mut cli, mut api) = (Vec::new(), Vec::new());
    rust_files(&root().join("cli/src"), &mut cli);
    rust_files(&root().join("crates/openecraft-api/src"), &mut api);
    rust_files(&root().join("crates/openecraft-model/src"), &mut api);
    let quoted = |t: &str| t.split('"').nth(1).map(str::to_string);
    let constant = |name: &str| {
        let value = api.iter().find_map(|(_, text)| {
            let after = text.split(&format!("pub const {name}: ")).nth(1)?;
            quoted(if after.starts_with('&') { after } else { after.split("name: ").nth(1)? })
        });
        value.unwrap_or_else(|| panic!("the constant {name} that names a tool is not found"))
    };
    let name = |t: &str| {
        let value = t.trim_start().strip_prefix("name: ")?;
        if value.starts_with('"') {
            return quoted(value);
        }
        let path = value.split([',', '\n']).next()?.trim().trim_end_matches(".name");
        path.rsplit("::").next().map(constant)
    };
    let tools: BTreeSet<String> = cli.iter().flat_map(|(_, text)| text.split("Tool {").skip(1)).filter_map(name).collect();
    assert!(["branch_merge", "branch_update", "sync_library"].iter().all(|t| tools.contains(*t)) && tools.len() > 50, "the tools of the command line are not found: {tools:?}");
    names.extend(tools);
    names.retain(|n| effect(n) == Effect::Change);
    names
}

/// A line of the table: the state of a step and its commands or note.
#[derive(Clone, Copy, Debug, PartialEq)]
enum State<'a> {
    Command(&'a str),
    Person,
    Follows,
    Gap,
}

/// The lines of the table with the files of a step that no command makes; what is wrong with it is added to `problems`.
fn table<'a>(text: &'a str, problems: &mut Vec<String>) -> BTreeMap<&'a str, (State<'a>, Option<&'a str>)> {
    let mut out = BTreeMap::new();
    for line in text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let cells: Vec<&str> = line.split('\t').collect();
        let state = match cells[..] {
            [_, _, rest, ..] if rest.trim().is_empty() => None,
            [_, "command", commands] => Some(State::Command(commands)),
            [_, "person", _] | [_, "person", _, _] => Some(State::Person),
            [_, "follows", _] | [_, "follows", _, _] => Some(State::Follows),
            [_, "gap", _] | [_, "gap", _, _] => Some(State::Gap),
            _ => None,
        };
        let Some(state) = state else {
            problems.push(format!("`{line}` is not <step><TAB><command, person, follows or gap><TAB><commands or note>, with <TAB><files> for a named step without a command"));
            continue;
        };
        if out.insert(cells[0], (state, cells.get(3).copied())).is_some() {
            problems.push(format!("`{}` is listed twice", cells[0]));
        }
    }
    out
}

const WHAT_TO_DO: &str = "Everything the editor changes has to be available to scripts and AI agents (AGENTS.md, \"Extensibility\"). Add a command for it to crates/openecraft-api/src/builtin/ (or a tool to cli/src/tools/ when it needs the session or the machine) and give the step the name of the command. If a command makes the same change under another name, add the line `<step><TAB>command<TAB><its name>` to openecraft/src/conventions/command_parity.txt. A step or function that was only renamed or moved needs its line there changed, nothing else. The other states of the file are for what no command may do: `person` for completing a release, an approval or a safety sign-off, `follows` for what is no change of its own (derived data, a step repeated or taken back); neither is a way around a missing command";

/// What is wrong between the steps found, the table and the commands.
fn parity_problems(found: &Found, text: &str, commands: &BTreeSet<String>) -> Vec<String> {
    let mut problems = Vec::new();
    let table = table(text, &mut problems);
    for (step, places) in found.named.iter().filter(|(step, _)| !commands.contains(*step) && !table.contains_key(step.as_str())) {
        let places = places.iter().map(String::as_str).collect::<Vec<_>>().join(", ");
        problems.push(format!("the step `{step}` of {places} has no command. {WHAT_TO_DO}"));
    }
    for place in found.open.iter().filter(|p| !table.contains_key(p.as_str())) {
        problems.push(format!("{place} changes the project in an edit without a name, not on the list. {WHAT_TO_DO} (the step is `{place}`)"));
    }
    for unread in &found.unread {
        problems.push(format!("{unread}. The test has to read every step from the source: call what makes it directly, and write its name as a literal or a constant where the step is made, or in each arm of the `match` that chooses it"));
    }
    for (step, (state, files)) in &table {
        // A further edit under the name of one that is listed is a new edit.
        let made: Option<BTreeSet<&str>> = found.named.get(*step).map(|places| places.iter().filter_map(|p| p.split("::").next()).collect());
        if let (Some(made), false) = (made, matches!(state, State::Command(_))) {
            let listed: BTreeSet<&str> = files.unwrap_or_default().split(' ').filter(|f| !f.is_empty()).collect();
            if made != listed {
                let made = made.into_iter().collect::<Vec<_>>().join(" ");
                problems.push(format!("`{step}` is made in `{made}`, its line names `{}`. If it only moved, change the files of the line; an edit that is new there needs a command", files.unwrap_or_default()));
            }
        }
        if !found.named.contains_key(*step) && !found.open.contains(*step) {
            problems.push(format!("the editor no longer makes `{step}`: remove its line from command_parity.txt"));
        } else if commands.contains(*step) {
            problems.push(match state {
                State::Person => format!("`{step}` is a command, but only a named person may complete it: an agent may prepare it, never do it"),
                _ => format!("`{step}` is a command now: remove its line from command_parity.txt"),
            });
        }
        if let State::Command(names) = state {
            let unknown = names.split(' ').filter(|n| !commands.contains(*n));
            problems.extend(unknown.map(|n| format!("`{step}`: `{n}` is no command or tool that changes the project")));
        }
    }
    problems
}

/// Every change of the project the editor makes is available as a command, reserved for a person, or a known gap.
#[test]
fn every_edit_of_the_editor_has_a_command() {
    let mut found = editor();
    let relays = found.unread.len();
    found.unread.retain(|u| !u.starts_with(RELAY));
    assert_eq!(relays - found.unread.len(), 1, "the relay is no longer found: {RELAY}");
    assert!(found.named.len() > 200 && found.open.len() > 50, "the scan lost the steps of the editor: {} named, {} open", found.named.len(), found.open.len());
    let problems = parity_problems(&found, PARITY, &commands());
    assert!(problems.is_empty(), "{} change(s) of the editor without a command:\n- {}", problems.len(), problems.join("\n- "));
}

/// What no command makes never grows.
#[test]
fn the_edits_without_a_command_only_shrink() {
    let mut problems = Vec::new();
    let table = table(PARITY, &mut problems);
    for (state, most) in MOST {
        let n = table.values().filter(|(s, _)| *s == state).count();
        if n > most {
            problems.push(format!("{n} lines are {state:?}, at most {most} may be: a new edit needs a command, not a line without one"));
        }
    }
    assert!(problems.is_empty(), "command_parity.txt:\n{}", problems.join("\n"));
}

fn scanned(text: &str) -> Found {
    let sources = [("crates/a/src/pane.rs".to_string(), text.to_string())];
    scan(&sources, &[("crates/b/src/held.rs".to_string(), "pub const RELEASE: &str = \"release\"; pub static SYNC: Spec = Spec { name: \"sync\" };".to_string())]).unwrap()
}

/// The names found in `body`, with a helper that names its step by a parameter.
fn names(body: &str) -> Vec<String> {
    let helper = "fn edit_copy(session: &mut Session, command: &str, f: impl FnOnce(&mut Project)) { session.edit_typed(Origin::Editor, command, |p| f(p)); }\n";
    let helper = if body.contains("edit_copy(") { helper } else { "" };
    let found = scanned(&format!("{helper}{body}"));
    assert!(found.unread.is_empty(), "{body}: {:?}", found.unread);
    found.named.into_keys().collect()
}

#[test]
fn a_name_is_followed_to_where_it_is_written() {
    // Directly, through a helper, and through a helper of a helper.
    assert_eq!(names("fn a(s: &mut S) { s.edit_ops(o, \"x\", ops); }"), ["x"]);
    assert_eq!(names("fn a(s: &mut S) { edit_copy(s, \"x\", f); }"), ["x"]);
    assert_eq!(names("fn b(s: &mut S, name: &str) { edit_copy(s, name, f) } fn a(s: &mut S) { b(s, \"x\") }"), ["x"]);
    assert_eq!(names("fn a(s: &mut S) { Session::edit_typed(s, o, \"x\", f) }"), ["x"]);
    // Imported under another name, the function or its module.
    let files = |text: &str| {
        let helper = "pub fn edit_step(s: &mut S, command: &str, f: F) { s.edit_typed(o, command, f) }".to_string();
        let found = scan(&[("crates/a/src/app.rs".to_string(), helper), ("crates/a/src/app/files.rs".to_string(), text.to_string())], &[]).unwrap();
        assert!(found.unread.is_empty(), "{text}: {:?}", found.unread);
        found.named.into_keys().collect::<Vec<_>>()
    };
    assert_eq!(files("use super::edit_step as step; fn a(s: &mut S) { step(s, \"x\", f) }"), ["x"]);
    assert_eq!(files("use crate::{app as panes, geom}; fn a(s: &mut S) { panes::edit_step(s, \"x\", f) }"), ["x"]);
    // Variables, also assigned later, branches, tuples and options.
    assert_eq!(names("fn a(s: &mut S) { let c = if on { \"x\" } else { \"y\" }; edit_copy(s, c, f) }"), ["x", "y"]);
    assert_eq!(names("fn a(s: &mut S) { let mut c = None; if on { c = Some(\"x\"); } if let Some(name) = c { edit_copy(s, name, f) } }"), ["x"]);
    assert_eq!(names("fn a(s: &mut S) { let (n, c) = match k { K::A => (1, \"x\"), K::B => (2, \"y\") }; edit_copy(s, c, f) }"), ["x", "y"]);
    // A name bound again is the nearer one.
    assert_eq!(names("fn a(s: &mut S) { let c = \"x\"; { let c = \"y\"; edit_copy(s, c, f) } }"), ["y"]);
    // Constants of other crates, a function and the field of a step.
    assert_eq!(names("fn a(s: &mut S) { edit_copy(s, held::RELEASE, f); edit_copy(s, held::SYNC.name, f) }"), ["release", "sync"]);
    assert_eq!(names("impl Step { fn command(&self) -> &str { match self { Step::A => \"x\", Step::B { .. } => \"y\" } } } fn a(s: &mut S, step: Step) { edit_copy(s, step.command(), f) }"), ["x", "y"]);
    assert_eq!(names("fn a(s: &mut S, step: Step) { match step { Step::Set { name, .. } => edit_copy(s, name, f) } } fn b() { a(s, Step::Set { name: \"x\", n: 1 }) }"), ["x"]);
    // A closure that names its step.
    assert_eq!(names("fn a(s: &mut S) { let set = |s: &mut S, c: &str| edit_copy(s, c, f); set(s, \"x\"); }"), ["x"]);
    // Comments, strings and tests name nothing.
    assert!(names("// s.edit_ops(o, \"x\", ops)\nfn a() { let t = \"s.edit_ops(o, x, ops)\"; }\n#[cfg(test)]\nfn b(s: &mut S) { s.edit_ops(o, \"x\", ops) }").is_empty());
}

/// A name that cannot be read is reported, never skipped.
#[test]
fn a_name_that_cannot_be_read_is_reported() {
    for body in [
        "fn a(s: &mut S) { s.edit_typed(o, &format!(\"set_{key}\"), f); }",
        "fn a(s: &mut S) { for c in list { s.edit_typed(o, c, f); } }",
        "fn a(s: &mut S) { s.edit_typed(o, elsewhere::name(), f); }",
        "fn a(s: &mut S) { s.edit_typed(o, UNKNOWN, f); }",
        "fn a(s: &mut S) { let c = \"x\".to_string() + key; s.edit_typed(o, &c, f); }",
        "fn a(s: &mut S) { let mut c = \"x\"; choose(&mut c); s.edit_typed(o, c, f); }",
        "fn a(s: &mut S) { run!(s.edit_typed(o, \"x\", f)); }",
        "fn a(s: &mut S, name: &str) { s.edit_typed(o, name, f); }",
        "fn a(s: &mut S) { with(S::edit_typed); }",
        "fn step(s: &mut S, name: &str) { s.edit_typed(o, name, f) } fn a(s: &mut S) { step(s, \"y\"); assert!(matches!(step(s, \"x\"), Ok(_))); }",
        "fn given(s: &mut Session, next: &Project) { s.apply_ops(ops); }",
        "fn edit_step<R>(s: &mut S, name: &str) { s.edit_typed(o, name, f) } fn a(s: &mut S) { edit_step(s, \"y\"); matches!(super::edit_step::<()>(s, \"x\"), Ok(_)); }",
        "fn a(s: &mut S) { run!('\"', s.edit_typed(o, \"x\", f)); }",
        "fn a(p: &mut CopyOnWrite<'_>) { run!(p.write().name = n); }",
        "pub use session::edit_typed as change;",
        "macro_rules! step { ($n:expr) => { session.edit_typed(o, $n, f) } }",
        "fn a(s: &mut S) { let c = None; s.edit_typed(o, c, f); }",
    ] {
        assert_eq!(scanned(body).unread.len(), 1, "{body}: {:?}", scanned(body));
    }
}

/// An edit without a name is found where it is made; what only passes it on is followed.
#[test]
fn an_edit_without_a_name_is_found() {
    let text = "use engine::CopyOnWrite;\nfn open(s: &mut Session, ops: Vec<TypedOp>) { s.apply_typed(ops); }\nfn draw(s: &mut Session) { open(s, ops) }\nfn view(p: &mut CopyOnWrite<'_>) { p.write_page(i).name = n; }\nfn path(s: &mut Session) { Session::apply_typed(s, made()); }\nfn file(fs: &Fs) { fs.write(path, bytes); }\nfn reads(p: &CopyOnWrite<'_>) { p.pages(); }";
    assert_eq!(scanned(text).open.into_iter().collect::<Vec<_>>(), ["crates/a/src/pane.rs::draw", "crates/a/src/pane.rs::path", "crates/a/src/pane.rs::view"]);
}

/// The table fails a step without a command, a line no longer needed, a command that does not exist and a command for
/// what only a person may do.
#[test]
fn the_parity_check_finds_every_kind_of_mistake() {
    let mut found = scanned("fn a(s: &mut S) { s.edit_ops(o, \"known\", ops); s.edit_ops(o, \"other\", ops); s.edit_ops(o, \"new\", ops); s.edit_ops(o, \"release\", ops); s.apply_ops(ops); }");
    let commands: BTreeSet<String> = ["known", "set_other"].map(str::to_string).into();
    let good = "other\tcommand\tset_other\nnew\tgap\tnote\tcrates/a/src/pane.rs\nrelease\tperson\tnote\tcrates/a/src/pane.rs\ncrates/a/src/pane.rs::a\tgap\tnote\n";
    assert_eq!(parity_problems(&found, good, &commands), Vec::<String>::new());
    let one = |text: &str, commands: &BTreeSet<String>, part: &str| {
        let problems = parity_problems(&found, text, commands);
        assert!(problems.len() == 1 && problems[0].contains(part), "{part}: {problems:?}");
    };
    one(&good.replace("new\tgap\tnote\tcrates/a/src/pane.rs\n", ""), &commands, "the step `new` of crates/a/src/pane.rs::a has no command");
    one(&good.replace("crates/a/src/pane.rs::a\tgap\tnote\n", ""), &commands, "without a name, not on the list");
    one(&good.replace("note\tcrates/a/src/pane.rs\nrelease", "note\tcrates/a/src/other.rs\nrelease"), &commands, "`new` is made in `crates/a/src/pane.rs`, its line names `crates/a/src/other.rs`");
    one(&format!("{good}gone\tgap\tnote\n"), &commands, "no longer makes `gone`");
    one(&format!("{good}known\tgap\tnote\tcrates/a/src/pane.rs\n"), &commands, "`known` is a command now");
    one(&good.replace("set_other", "get_other"), &commands, "`get_other` is no command");
    assert!(parity_problems(&found, &good.replace("new\tgap\tnote", "new\tgap\t"), &commands)[0].contains("is not <step>"));
    let with_release: BTreeSet<String> = commands.iter().cloned().chain(["release".to_string()]).collect();
    one(good, &with_release, "only a named person may complete it");
    found.unread.insert("crates/a/src/pane.rs::b: `name` comes from a loop".to_string());
    assert!(parity_problems(&found, good, &commands)[0].contains("write its name as a literal"));
}
