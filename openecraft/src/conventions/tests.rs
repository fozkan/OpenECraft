use super::*;
use std::path::Path;

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(rust_files(&path));
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
    out
}

/// The split project folder is reached through `store` (`ProjectStore`, `FolderStore`):
/// only `store` itself and `storage` name the folder module, so storage logic outside fails here.
#[test]
fn the_storage_folder_module_is_named_only_inside_store() {
    let (module, needle) = ("folder", format!("{}::{}", "storage", "folder"));
    let mut found = Vec::new();
    for file in all_rust_files() {
        let text = std::fs::read_to_string(&file).unwrap();
        let inside = file.strip_prefix(core_src()).is_ok_and(|p| p.starts_with("storage") || p.starts_with("store") || p == Path::new("store.rs"));
        let names_it = text.lines().any(|l| !l.trim_start().starts_with("//") && (l.contains(&needle) || (l.contains("storage::{") && l.contains(module))));
        if !inside && names_it {
            found.push(file.display().to_string());
        }
    }
    assert!(found.is_empty(), "use store::FolderStore instead of the storage folder module in:\n{}", found.join("\n"));
}

/// Plan 3.6: the title blocks are read through the standards of the project (`forms::find`, `forms::names`,
/// `Project::library_title_block`). Only these files name the field that holds General's own: they edit, count,
/// convert or store it, or follow the rename of a property through General and every standard (`schema.rs`).
const GENERAL_TITLE_BLOCKS: &[&str] = &[
    "crates/openecraft-api/src/builtin/sheets.rs",
    "crates/openecraft-core/src/forms.rs",
    "crates/openecraft-core/src/storage/library.rs",
    "crates/openecraft-core/src/transfer.rs",
    "crates/openecraft-core/src/unused_items.rs",
    "crates/openecraft-epr/src/epr/convert.rs",
    "crates/openecraft-model/src/identity.rs",
    "crates/openecraft-model/src/model/standards.rs",
    "crates/openecraft-model/src/schema.rs",
    "crates/openecraft-model/src/text_sizes.rs",
    "crates/openecraft-panes/src/app/forms_ui.rs",
];

#[test]
fn title_blocks_are_read_through_the_standards() {
    let names = |text: &str| text.lines().any(|l| !l.trim_start().starts_with("//") && l.contains("forms.title_blocks"));
    let found: Vec<String> = all_rust_files()
        .iter()
        .filter(|f| !is_test_file(f) && names(&std::fs::read_to_string(f).unwrap()))
        .map(|f| display(f))
        .filter(|n| !GENERAL_TITLE_BLOCKS.contains(&n.as_str()))
        .collect();
    assert_pins_in_use(GENERAL_TITLE_BLOCKS, names);
    assert!(found.is_empty(), "read title blocks with forms::find, forms::names or Project::library_title_block in: {found:?}");
}

/// Plan 3.6: the report forms, schemes and definitions are read through the standards of the project too
/// (`forms::report_form`, `forms::schemes`, `forms::report_definitions`, `Project::library_report_*`). Only these
/// files name the fields that hold General's own.
const GENERAL_REPORT_FORMS: &[&str] = &[
    "crates/openecraft-api/src/builtin/reports.rs",
    "crates/openecraft-core/src/forms.rs",
    "crates/openecraft-core/src/storage/library.rs",
    "crates/openecraft-core/src/transfer.rs",
    "crates/openecraft-core/src/unused_items.rs",
    "crates/openecraft-model/src/identity.rs",
    "crates/openecraft-model/src/model/standards.rs",
    "crates/openecraft-model/src/schema.rs",
    "crates/openecraft-model/src/text_sizes.rs",
    "crates/openecraft-panes/src/app/forms_ui.rs",
];

#[test]
fn report_forms_are_read_through_the_standards() {
    let names = |text: &str| text.lines().any(|l| !l.trim_start().starts_with("//") && ["forms.reports", "forms.schemes", "forms.report_defs"].iter().any(|f| l.contains(f)));
    let found: Vec<String> = all_rust_files()
        .iter()
        .filter(|f| !is_test_file(f) && names(&std::fs::read_to_string(f).unwrap()))
        .map(|f| display(f))
        .filter(|n| !GENERAL_REPORT_FORMS.contains(&n.as_str()))
        .collect();
    assert_pins_in_use(GENERAL_REPORT_FORMS, names);
    assert!(found.is_empty(), "read report forms with forms::report_form, forms::schemes, forms::report_definitions or Project::library_report_* in: {found:?}");
}

/// Plan 3.6: the global replacement tables, the labeling schemes, the import schemes and the export profiles are read
/// through the standards of the project too (`tables::lookup`, `marking::schemes`, `interchange::schemes`,
/// `interchange::profiles`, `Project::library_*`). Only these files name the fields that hold General's own.
const GENERAL_NAMED_KINDS: &[&str] = &[
    "crates/openecraft-api/src/builtin/management.rs",
    "crates/openecraft-api/src/builtin/numbering.rs",
    "crates/openecraft-api/src/builtin/wiring.rs",
    "crates/openecraft-api/src/builtin/workflow_bundles.rs",
    // The order of the tree is written to General's scheme.
    "crates/openecraft-core/src/item_numbers.rs",
    "crates/openecraft-core/src/storage/library.rs",
    "crates/openecraft-core/src/storage/merge.rs",
    "crates/openecraft-core/src/unused_items.rs",
    "crates/openecraft-design/src/interchange.rs",
    "crates/openecraft-design/src/macro_boxes/schemes.rs",
    "crates/openecraft-model/src/identity.rs",
    "crates/openecraft-model/src/model/designation_schemes.rs",
    "crates/openecraft-model/src/model/member_numbering.rs",
    "crates/openecraft-model/src/model/parts_import_scheme.rs",
    "crates/openecraft-model/src/model/standards.rs",
    // The rename of a property follows General and every standard.
    "crates/openecraft-model/src/schema.rs",
    "crates/openecraft-panes/src/app/engineering/steps.rs",
];

#[test]
fn kinds_chosen_by_name_are_read_through_the_standards() {
    let fields = ["property_db.replacements", "marking.schemes", "integration.import_schemes", "integration.export_profiles", "prj.numbering_schemes", "prj.comparison_schemes", "prj.macro_update_schemes", "scheme_bundles.bundles", "prj.member_numberings", "prj.designation_schemes", "prj.parts_import_schemes"];
    let names = |text: &str| text.lines().any(|l| !l.trim_start().starts_with("//") && fields.iter().any(|f| l.contains(f)));
    let found: Vec<String> = all_rust_files()
        .iter()
        .filter(|f| !is_test_file(f) && names(&std::fs::read_to_string(f).unwrap()))
        .map(|f| display(f))
        .filter(|n| !GENERAL_NAMED_KINDS.contains(&n.as_str()))
        .collect();
    assert_pins_in_use(GENERAL_NAMED_KINDS, names);
    assert!(found.is_empty(), "read these kinds with tables::lookup, marking::schemes, interchange::schemes, interchange::profiles, item_numbers::schemes or Project::library_* in: {found:?}");
}

/// Plan 2.20 PR 4: the number of a connection is on its definition points. `Wire::number` and
/// `Wire::number_fixed` are deprecated, so a new write warns (and clippy fails); only these files
/// may allow it: the load migration of older files and the wire fallback of the read funnel.
/// This list may only shrink.
const LEGACY_WIRE_NUMBER: &[&str] = &[
    // the load migration (`Project::normalize`) and the clear of the wires of a pasted clip
    "crates/openecraft-model/src/model.rs",
    // the number a wire of a project not normalized gives (`wirenum::wire_number`, `fixed_in`, `numbers_in`)
    "crates/openecraft-design/src/wirenum.rs",
];

#[test]
fn wire_numbers_are_written_only_by_the_load_migration() {
    let mut found = Vec::new();
    for file in all_rust_files().into_iter().filter(|f| !is_test_file(f)) {
        let name = display(&file);
        if LEGACY_WIRE_NUMBER.contains(&name.as_str()) {
            continue;
        }
        if allows_deprecated(&std::fs::read_to_string(&file).unwrap()) {
            found.push(name);
        }
    }
    assert_pins_in_use(LEGACY_WIRE_NUMBER, allows_deprecated);
    let model = std::fs::read_to_string(root().join(LEGACY_WIRE_NUMBER[0])).unwrap().replace("\r\n", "\n");
    for field in ["pub number: String,", "pub number_fixed: bool,"] {
        let held = model.split("pub struct Wire {").nth(1).and_then(|w| w.split(field).next()).is_some_and(|before| before.trim_end().lines().last().is_some_and(|l| l.trim_start().starts_with("#[deprecated")));
        assert!(held, "Wire::{field} stays deprecated");
    }
    assert!(found.is_empty(), "write the number of a connection on its definition points (`connection::set_number`), not on its wires, in:\n{}", found.join("\n"));
}

/// Files that still read and write a project folder through `ProjectFolder` itself (load,
/// save, commit, archive, import) instead of the `ProjectStore` trait (`ProjectFolderStore`,
/// roadmap 3.2). New code goes through the trait; this list may only shrink.
/// What is left is the archive (`.oecz`) of a folder (one of a project without a folder is
/// `ArchiveStore`): it packs the `models/` and `library/`
/// files of the folder itself, which are no part of a store's project.
const PROJECT_FOLDER_CALLERS: &[&str] = &["cli/src/tools/management.rs", "openecraft/src/app/projects_ui.rs"];

#[test]
fn project_folders_are_reached_through_the_store_by_new_code() {
    let mut found = Vec::new();
    for file in all_rust_files() {
        let name = display(&file);
        if name.starts_with("crates/openecraft-core/src/store") || name == "openecraft/src/conventions/tests.rs" || is_test_file(&file) || PROJECT_FOLDER_CALLERS.contains(&name.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        if names_project_folder(&text) {
            found.push(name);
        }
    }
    assert!(found.is_empty(), "use ProjectStore (ProjectFolderStore) instead of ProjectFolder in:\n{}", found.join("\n"));
    assert_pins_in_use(PROJECT_FOLDER_CALLERS, names_project_folder);
}

fn names_project_folder(text: &str) -> bool {
    let names_it = |l: &str| l.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "ProjectFolder");
    text.lines().any(|l| !l.trim_start().starts_with("//") && names_it(l))
}

/// The modules of the project store read and write files through the file system layer
/// (`fsys`, roadmap 3.30), so that every store runs on every implementation of it (the
/// desktop, memory, later the browser's private file system and the phone apps).
const STORE_MODULES: &[&str] = &[
    "crates/openecraft-core/src/archive.rs",
    "crates/openecraft-core/src/store.rs",
    "crates/openecraft-core/src/store/",
    "crates/openecraft-core/src/storage/folder.rs",
    "crates/openecraft-core/src/storage/stamps.rs",
    "crates/openecraft-core/src/working_copy.rs",
    // The session opens, saves and journals a project folder on the file system it is given
    // (the browser's mirror; roadmap 3.30 slice 3).
    "crates/openecraft-session/src/session.rs",
    "crates/openecraft-session/src/copies.rs",
];

/// The file calls of the standard library a store module must not make: `std::fs` (named
/// in a path or imported), and the methods of `Path` that ask the file system.
fn file_calls(text: &str) -> Vec<String> {
    const CALLS: &[&str] = &[
        "File::",
        "OpenOptions",
        ".is_file()",
        ".is_dir()",
        ".exists()",
        ".try_exists(",
        ".metadata()",
        ".symlink_metadata()",
        ".read_dir()",
        ".read_link()",
        ".canonicalize()",
        "Path::exists",
        "Path::is_file",
        "Path::is_dir",
    ];
    let mut found = Vec::new();
    for line in text.lines() {
        let code = line.split("//").next().unwrap_or_default();
        // `fs::` of `std`, not `fsys::` or a field `self.fs`.
        let std_fs = code.match_indices("fs::").any(|(at, _)| code[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric() && c != '_' && c != '.'));
        let imports_fs = code.trim_start().trim_start_matches("pub ").starts_with("use std::") && code.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "fs");
        let calls = CALLS.iter().copied().filter(|c| code.contains(c));
        found.extend(std_fs.then_some("fs::").into_iter().chain(imports_fs.then_some("use std::fs")).chain(calls).map(|c| format!("{c} in `{}`", line.trim())));
    }
    found
}

#[test]
fn store_modules_call_files_only_through_the_file_system_layer() {
    let mut found = Vec::new();
    for file in all_rust_files() {
        let name = display(&file);
        if is_test_file(&file) || !STORE_MODULES.iter().any(|m| if m.ends_with('/') { name.starts_with(m) } else { name == *m }) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        found.extend(file_calls(&text).into_iter().map(|c| format!("{name}: {c}")));
    }
    assert!(found.is_empty(), "call files through `fs: &dyn FileSystem` (openecraft_core::fsys) instead:\n{}", found.join("\n"));
}

/// Functions of store modules that may read the clock of std: the writer thread of the
/// operation journal (its batching and flush timers), which runs only where there are
/// threads (not in the browser, where the journal writes inline), and the deadline of the
/// handshake of a share on its socket (the browser has none). The rest of the file is
/// checked, its imports too.
const STD_CLOCK_CALLERS: &[(&str, &str)] = &[("crates/openecraft-core/src/store/journal.rs", "fn run("), ("crates/openecraft-core/src/store/share/wire.rs", "fn deadline(")];

/// Modules outside the store that it calls and that must not read the clock of std either:
/// the record of the computer the working copy keeps (its temporary file).
const CLOCK_MODULES: &[&str] = &["crates/openecraft-model/src/working_copy.rs"];

/// The calls of std that panic in the browser (`wasm32-unknown-unknown`: no clock, no
/// process) and that a store module must not make: the time comes from the file system
/// (`FileSystem::now`, the page's clock on the browser's mirror), a number of its own
/// from `FileSystem::nonce` (roadmap 3.30 slice 3). Besides the calls: the time since
/// (`elapsed`), std's monotonic clock (`Instant`, whose only source is the clock) and a
/// clock imported under another name.
fn std_clock_calls(text: &str) -> Vec<String> {
    const CALLS: &[&str] = &["SystemTime::now", "process::id", ".elapsed("];
    let words = |code: &str| code.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "Instant");
    let alias = |code: &str| code.trim_start().starts_with("use ") && code.contains(" as ") && (code.contains("SystemTime") || code.contains("time::"));
    text.lines()
        .filter_map(|line| {
            let code = line.split("//").next().unwrap_or_default();
            let call = CALLS.iter().find(|c| code.contains(*c)).copied().or_else(|| words(code).then_some("Instant")).or_else(|| alias(code).then_some("an alias of std's clock"));
            call.map(|c| format!("{c} in `{}`", line.trim()))
        })
        .collect()
}

/// `text` without the function that starts with `function` (to the next `}` at the start of
/// a line) and without the imports, which only that function may need.
fn outside_function(text: &str, function: &str) -> String {
    let mut inside = false;
    let mut kept = String::new();
    for line in text.lines() {
        if line.starts_with(function) {
            inside = true;
        }
        let import = line.starts_with("use ") && !line.contains(" as ");
        if !inside && !import {
            kept.push_str(line);
            kept.push('\n');
        }
        if inside && line.starts_with('}') {
            inside = false;
        }
    }
    kept
}

#[test]
fn store_modules_read_no_clock_or_process_of_std() {
    let mut found = Vec::new();
    for file in all_rust_files() {
        let name = display(&file);
        let in_store = STORE_MODULES.iter().any(|m| if m.ends_with('/') { name.starts_with(m) } else { name == *m });
        if is_test_file(&file) || !(in_store || CLOCK_MODULES.contains(&name.as_str())) {
            continue;
        }
        let mut text = std::fs::read_to_string(&file).unwrap();
        for (_, function) in STD_CLOCK_CALLERS.iter().filter(|(pinned, _)| *pinned == name) {
            text = outside_function(&text, function);
        }
        found.extend(std_clock_calls(&text).into_iter().map(|c| format!("{name}: {c}")));
    }
    for (pinned, function) in STD_CLOCK_CALLERS {
        let text = std::fs::read_to_string(root().join(pinned)).unwrap();
        let body: String = text.lines().skip_while(|l| !l.starts_with(function)).take_while(|l| !l.starts_with('}')).collect::<Vec<_>>().join("\n");
        assert!(!std_clock_calls(&body).is_empty(), "remove {pinned} `{function}` from STD_CLOCK_CALLERS, it no longer reads the clock");
    }
    for module in CLOCK_MODULES {
        assert!(root().join(module).is_file(), "{module} moved: update CLOCK_MODULES");
    }
    assert!(found.is_empty(), "they panic in the browser: take the time from `fs.now()` and a number from `fs.nonce()` instead:\n{}", found.join("\n"));
}

#[test]
fn the_clock_guard_finds_the_calls_of_std() {
    assert_eq!(std_clock_calls("let t = std::time::SystemTime::now();").len(), 1);
    assert_eq!(std_clock_calls("let t = Instant::now();\nlet p = std::process::id();").len(), 2);
    assert!(std_clock_calls("let t = fs.now(); // not SystemTime::now").is_empty());
    // The other ways to the clock: the time since, the type of std's monotonic clock, an alias.
    assert_eq!(std_clock_calls("let age = UNIX_EPOCH.elapsed();\nlet d = t.elapsed();").len(), 2);
    assert_eq!(std_clock_calls("fn wait(until: Option<Instant>) {}").len(), 1);
    assert_eq!(std_clock_calls("use std::time::SystemTime as Clock;").len(), 1);
    assert!(std_clock_calls("let t: SystemTime = fs.now(); // an Instantly kept time").is_empty());
    // A pinned function is let through, not the rest of its file.
    let journal = "use std::time::{Duration, Instant};\nfn inline() {\n    let t = Instant::now();\n}\nfn run(w: Writer) {\n    let t = Instant::now();\n}\n";
    assert_eq!(std_clock_calls(&outside_function(journal, "fn run(")).len(), 1, "the inline path");
    assert!(std_clock_calls(&outside_function("use std::time::Instant;\nfn run() {\n    Instant::now();\n}\n", "fn run(")).is_empty());
}

#[test]
fn the_file_call_guard_finds_std_and_path_calls() {
    assert_eq!(file_calls("let b = std::fs::read(&p)?;").len(), 1);
    assert_eq!(file_calls("if path.is_file() {").len(), 1);
    for call in [
        "use std::{fs, io};",
        "use std::fs;",
        "    fs::remove_file(p)?;",
        "(fs::rename(a, b), fs::create_dir_all(d), fs::copy(a, b))",
        "let m = p.symlink_metadata()?;",
        "let to = p.read_link()?;",
        "if Path::exists(&p) {",
        "paths.filter(|p| Path::is_dir(p))",
        "let x = 1;\nstd::fs::write(p, b)?; // the disk",
    ] {
        assert!(!file_calls(call).is_empty(), "{call}");
    }
    assert!(file_calls("fs.read(&p)?; fs.is_file(&p); fsys::native(); self.fs.write(&p, b); crate::fsys::Native; my_fs::x();").is_empty(), "calls through the layer pass");
    assert!(file_calls("use std::path::{Path, PathBuf};").is_empty());
    assert!(file_calls("    // std::fs::read").is_empty(), "comments pass");
    assert!(file_calls("let n = 1; // std::fs::read").is_empty(), "comments at the end pass");
}

/// Whether `text` allows or expects the lint `deprecated` (`allow(deprecated)`,
/// `expect(unused, deprecated)`, …).
fn allows_deprecated(text: &str) -> bool {
    ["allow(", "expect("].iter().any(|open| {
        text.match_indices(open).any(|(i, _)| {
            let inner = &text[i + open.len()..];
            inner[..inner.find(')').unwrap_or(inner.len())].split(',').any(|lint| lint.trim() == "deprecated")
        })
    })
}

#[test]
fn every_way_to_allow_deprecated_is_found() {
    let lint = "deprecated";
    for text in [format!("#[allow({lint})]"), format!("#[expect({lint})]"), format!("#![allow({lint}, unused)]"), format!("#[allow(unused,\n {lint})]")] {
        assert!(allows_deprecated(&text), "{text}");
    }
    assert!(!allows_deprecated(&format!("#[{lint}] #[allow(unused)] allow(not_{lint})")));
}

/// A pinned file that no longer uses the pinned API has to leave its list: the lists only shrink.
fn assert_pins_in_use(pins: &[&str], uses: impl Fn(&str) -> bool) {
    let stale: Vec<_> = pins.iter().filter(|name| !uses(&std::fs::read_to_string(root().join(name)).unwrap())).collect();
    assert!(stale.is_empty(), "remove from the pinned list, they no longer use the API: {stale:?}");
}

fn all_rust_files() -> Vec<PathBuf> {
    source_dirs().iter().flat_map(|d| rust_files(d)).collect()
}

fn display(path: &Path) -> String {
    path.strip_prefix(root()).unwrap_or(path).display().to_string().replace('\\', "/")
}

fn is_test_file(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()) == Some("tests.rs")
}

/// Unit tests live in `<crate>/src/<module>/tests.rs`, never inline in the module file.
#[test]
fn unit_tests_are_in_separate_files() {
    let mut violations = Vec::new();
    for path in all_rust_files().into_iter().filter(|p| !is_test_file(p)) {
        let text = std::fs::read_to_string(&path).unwrap();
        let name = display(&path);
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let t = line.trim();
            if t.starts_with("//") {
                continue;
            }
            if t.starts_with("#[test]") || t.starts_with("mod tests {") || t.starts_with("mod tests{") {
                violations.push(format!("{name}:{}: inline test code – move it to {}", i + 1, tests_path(&name)));
            }
            if t == "mod tests;" && (i == 0 || lines[i - 1].trim() != "#[cfg(test)]") {
                violations.push(format!("{name}:{}: `mod tests;` must be preceded by `#[cfg(test)]`", i + 1));
            }
        }
    }
    assert!(violations.is_empty(), "test layout violations (see AGENTS.md):\n{}", violations.join("\n"));
}

/// The readers of other CAD programs. They fill a model of their own (`openecraft_import::model` and the tables of the
/// file), whose fields partly have the names of those of the project; the guards of these fields do not mean them. What
/// becomes of it in the project is written by `openecraft-import/src/output`, which every guard checks.
const READERS: [&str; 9] = [
    "crates/openecraft-acade/", "crates/openecraft-eplan/", "crates/openecraft-fluidsim/", "crates/openecraft-kicad/src/kicad/sch",
    "crates/openecraft-qet/", "crates/openecraft-see/", "crates/openecraft-splan/", "crates/openecraft-tia/", "crates/openecraft-wscad/",
];

fn fills_its_own_model(path: &Path) -> bool {
    let path = display(path).replace('\\', "/");
    READERS.iter().any(|r| path.starts_with(r))
}

/// Every `tests.rs` belongs to a module file next to its directory (`foo.rs` + `foo/tests.rs`).
#[test]
fn test_files_belong_to_a_module() {
    let mut orphans = Vec::new();
    for path in all_rust_files().into_iter().filter(|p| is_test_file(p)) {
        let dir = path.parent().unwrap();
        let module_file = dir.with_extension("rs");
        let declared = std::fs::read_to_string(&module_file)
            .map(|t| t.lines().any(|l| l.trim() == "mod tests;"))
            .unwrap_or(false);
        if !declared {
            orphans.push(format!(
                "{} is not declared via `#[cfg(test)] mod tests;` in {}",
                display(&path),
                display(&module_file)
            ));
        }
    }
    assert!(orphans.is_empty(), "{}", orphans.join("\n"));
}

fn tests_path(module_file: &str) -> String {
    format!("{}/tests.rs", module_file.trim_end_matches(".rs"))
}

#[test]
fn all_workspace_crates_are_checked() {
    let dirs = source_dirs();
    for member in ["openecraft/src", "crates/openecraft-parts/src", "crates/openecraft-ui/src", "parts-server/src", "parts-manager/src"] {
        assert!(dirs.iter().any(|d| d.ends_with(member)), "{member} missing in {dirs:?}");
    }
}

/// UI crates (the others have no user-visible texts of their own).
fn ui_source_files() -> Vec<PathBuf> {
    ["openecraft/src", "crates/openecraft-shell/src", "crates/openecraft-canvas/src", "crates/openecraft-ui/src", "parts-manager/src", "website/src"]
        .iter()
        .flat_map(|d| rust_files(&root().join(d)))
        .filter(|p| !is_test_file(p))
        .collect()
}

/// Texts shown to the user go through `tr` / `tr_fmt!` (see AGENTS.md, languages): a
/// widget call with a plain string literal is an untranslated text.
#[test]
fn ui_texts_are_translated() {
    let calls = [
        ".button(\"", ".small_button(\"", ".label(\"", ".heading(\"", ".weak(\"", ".strong(\"", ".link(\"", ".menu_button(\"",
        ".collapsing(\"", ".on_hover_text(\"", ".hint_text(\"", ".selectable_label(", ".selected_text(\"", ".hyperlink_to(\"",
        "Button::new(\"", "RichText::new(\"", "Window::new(\"",
    ];
    let mut violations = Vec::new();
    for path in ui_source_files() {
        let text = std::fs::read_to_string(&path).unwrap();
        for (i, line) in text.lines().enumerate() {
            let t = line.trim();
            if t.starts_with("//") {
                continue;
            }
            for call in calls {
                let mut rest = t;
                while let Some(at) = rest.find(call) {
                    let after = &rest[at + call.len()..];
                    rest = after;
                    if !call.ends_with('"') {
                        continue;
                    }
                    let literal: String = after.chars().take_while(|c| *c != '"').collect();
                    let letters = literal.chars().filter(|c| c.is_alphabetic()).count();
                    if letters >= 3 {
                        violations.push(format!("{}:{}: {t}", display(&path), i + 1));
                    }
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "texts shown in the UI must be translated: wrap them in `tr(\"…\")` / `tr_fmt!(…)` and add them to crates/openecraft-i18n/src/catalog/<area>/required.tsv (English, German, French, Spanish; `cargo run -p openecraft-i18n --example tidy` places and sorts them):\n{}",
        violations.join("\n")
    );
}

/// A `DragValue` with a range clamps the value it shows into the range by default, also
/// when nobody edits it: a stored value outside the range (an imported form, a value set
/// by the command line) is changed by looking at it (#365). Every ranged one says how it
/// treats existing values: `clamp_existing_to_range(false)` for data, `(true)` only for
/// UI state that must stay in the range (e.g. an index).
#[test]
fn drag_values_keep_the_values_they_show() {
    let mut violations = Vec::new();
    for path in all_rust_files().into_iter().filter(|p| !is_test_file(p)) {
        let text = std::fs::read_to_string(&path).unwrap();
        for (line, methods) in drag_value_chains(&text) {
            if methods.iter().any(|m| m == "range") && !methods.iter().any(|m| m == "clamp_existing_to_range") {
                violations.push(format!("{}:{line}", display(&path)));
            }
        }
    }
    assert!(violations.is_empty(), "a DragValue with a range changes the value it shows: add `.clamp_existing_to_range(false)`:\n{}", violations.join("\n"));
}

#[test]
fn drag_value_chains_are_read_across_lines() {
    let text = "let a = ui.add(egui::DragValue::new(&mut v.x).speed(0.5));\n\
        // ui.add(egui::DragValue::new(&mut old).range(0..=1));\n\
        ui.add(egui::DragValue::new(&mut f(\"(\", ')'))\n    .range(lo..=hi.min(9))\n    // the unit\n    .suffix(\" mm)\"))\n\
        .on_hover_text(tr(\"x\"));\n";
    let chains = drag_value_chains(text);
    assert_eq!(chains, vec![(1, vec!["speed".to_string()]), (3, vec!["range".to_string(), "suffix".to_string()])]);
}

/// Dependency rules inside `openecraft-core` (see `docs/architecture.md`): a module may
/// refer only to the modules listed for it, which pins the current graph so that no new
/// edge appears unnoticed. Remove an entry from a list when you take a dependency away;
/// add one only with a reason. The layers are the target order; entries that point
/// upwards are the known exceptions.
const CORE_RULES: &[(&str, &[&str])] = &[
    // 1 foundations: the modules of `openecraft-base` (see `base_modules`), which cannot
    // refer to core at all; the compiler enforces that
    // 2 symbols
    // the shipped symbols are read as the symbol files of a project (`symlib::to_def`, roadmap 3.32)
    ("symbols", &["geom", "symlib"]),
    // item_number, item_schemes: a pinned symbol is found by its item number (roadmap 3.7).
    ("symlib", &["geom", "item_number", "item_schemes", "model", "symbols", "text"]),
    // 3 the project file format (data only)
    ("model", &["finite", "geom", "graphics", "item_number", "objectid", "options", "phases", "placements", "properties", "sort_key", "structure", "symbols", "symlib", "table", "units", "uuid"]),
    // 4 evaluation of the model
    ("index", &["changes", "frame", "geom", "model", "properties", "references", "sections", "structure", "symbols", "symlib"]),
    // text: a moved symbol still takes the path function text it took (`read_alike`, F02.13)
    ("netlist", &["changes", "device_boxes", "frame", "geom", "harness", "issue", "model", "panel", "parallel", "potentials", "strips", "symbols", "symlib", "text", "wirenum"]),
    ("structure", &["geom", "model", "ops", "sections", "sort_key"]),
    ("sections", &["model"]),
    ("placements", &["engine", "model", "representation", "symbols"]),
    ("points", &["model", "symbols", "symlib"]),
    ("representation", &["model", "settings", "symbols"]),
    ("symbol_inputs", &["geom", "issue", "model", "netlist", "ops", "symbols", "symlib"]),
    ("adoption", &["device_boxes", "issue", "model", "ops", "placement_ops", "strips", "symbols"]),
    // placement_ops: the connection points the drawn pieces of a terminal leave free (`strips::distributed`, #2947)
    ("placement_ops", &["adoption", "device_boxes", "geom", "model", "ops", "panel", "part_macros", "placements", "properties", "representation", "routing", "shield_point", "strips", "symbols", "symlib"]),
    ("shield_point", &["issue", "model"]),
    ("engine", &["finite", "geom", "limits", "model", "objectid", "options"]),
    ("page_tree", &["model", "sections", "structure"]),
    ("allocation", &["frame", "geom", "model"]),
    ("frame", &["geom", "model"]),
    ("draw", &["geom", "model", "symbols", "text", "text_height"]),
    ("dxf_header", &[]),
    // settings: which path function text a kind of function takes (F02.13)
    ("text", &["frame", "geom", "model", "settings", "symbols", "text_height"]),
    ("numbering", &["allocation", "frame", "geom", "index", "letter_codes", "model", "ops", "placements", "sections", "structure"]),
    ("arrange", &["adoption", "geom", "model", "ops", "routing", "symlib"]),
    ("search", &["format_lang", "model", "options", "properties", "schema", "structure", "symbols"]),
    ("device_merge", &["model", "placement_ops", "properties", "symbols"]),
    ("unplaced", &["index", "letter_codes", "model", "ops", "parts", "plc", "plc_hw", "plugs", "symbols"]),
    ("function_texts", &["frame", "functions", "model", "properties", "representation", "structure"]),
    // schema: the short name of a property, which a placeholder may say (F11.1)
    ("unused_items", &["block_format", "forms", "frame", "functions", "marking", "model", "preplanning", "properties", "schema"]),
    ("mounting", &["model"]),
    // functions: the filter of a numbering names function definitions (F25.3)
    ("wirenum", &["frame", "functions", "model", "netlist"]),
    ("changes", &["engine", "model", "options"]),
    ("history", &["changes", "model", "engine"]),
    ("translation", &["model"]),
    ("options", &["model"]),
    ("objectid", &[]),
    // The ids an edit of pages syncs: what uses them is counted by the tags (identity) and the levels (structure).
    ("id_use", &["identity", "model", "options", "schema", "structure"]),
    ("identity", &["model", "objectid", "options", "properties", "schema", "uuid"]),
    ("names", &["issue", "model", "structure"]),
    // what the planning tree and the compressing of a project share (roadmap 3.23)
    ("planning", &["model", "structure"]),
    ("potentials", &["functions", "model", "netlist", "units", "wirenum"]),
    ("tracking", &["functions", "model", "netlist", "parts", "potentials", "symbols"]),
    ("functions", &["model", "parts", "properties", "props", "symbols", "symlib"]),
    ("item_schemes", &["functions", "item_number", "model", "symbols"]),
    // text: device.shown_function_text is the function text a page shows (3.20, E6).
    // geom: the place a position is shown from (`position_from`, #1813)
    ("properties", &["block_format", "format_lang", "frame", "functions", "geom", "model", "parts", "placements", "props", "references", "schema", "sections", "settings", "sizing", "structure", "symbols", "text", "text_height", "units"]),
    ("settings", &["history", "model", "properties", "representation", "text_height"]),
    // the texts of placed properties a released page shows
    ("release_guard", &["model", "props"]),
    ("text_sizes", &["forms", "model", "options", "settings", "symbols", "text_height"]),
    ("block_format", &["format_lang", "model", "properties", "schema"]),
    // the variants of a part chosen by a rule read at the device (roadmap 4.4)
    ("variant_rules", &["block_format", "model", "parts", "properties"]),
    // symbols: what a signal passes through (`signal_target`, #1813)
    ("schema", &["block_format", "model", "options", "points", "properties", "symbols", "units"]),
    ("property_gallery", &["block_format", "format_lang", "model", "properties", "schema"]),
    // block_format, format_lang, placements, text_height: the parts of a property text, where they are drawn and
    // where their links lead (`props::parts`, #1813)
    ("props", &["block_format", "draw", "format_lang", "frame", "geom", "graphics", "model", "placements", "properties", "references", "symbols", "symlib", "text", "text_height", "translation", "uuid"]),
    // 5 feature logic and page editing
    // ops, pinout, cabledef, conndef, tables, text_fields, epj: the core given to a wire goes onto the core row of its
    // cable (`line::assign`), the core a wire shows is read from the rows (`line::cores_of`, `potentials::row_core`;
    // roadmap 2.29 PR 3b-2)
    // plugs: a placed or pasted pin takes the next open pin of the definition of its plug (F08.15)
    ("ops", &["device_boxes", "document", "electrofluid", "engine", "functions", "geom", "graphics", "harness", "letter_codes", "line", "model", "placements", "plc_hw", "plugs", "properties", "references", "sections", "structure", "symbol_inputs", "symbols", "symlib", "text"]),
    ("letter_codes", &["issue", "model", "ops", "parts", "structure", "symbols", "symlib"]),
    // panel, installation, electrical, inspection, loads, emc: the kind of a placed symbol by its
    // function definition (`functions::kind_of`, `functions::residual_release`, #1065)
    ("panel", &["climate", "electrofluid", "functions", "geom", "harness", "issue", "model", "netlist", "parts", "production", "raster", "shortest", "sizing", "strips", "symbols", "symlib", "wallscan"]),
    // climate: the power loss of a device is its property `device.power_loss` (#1473)
    ("climate", &["issue", "model", "panel", "parts", "properties", "ratings", "sizing", "strips", "table"]),
    ("manufacturing", &["geom", "model", "panel", "parts", "production", "zip"]),
    // a pump put on a pipe is cut in at both ports (roadmap F05.2)
    ("flow", &["fluid", "geom", "model", "symbols", "symlib"]),
    ("placing", &["device_boxes", "geom", "model", "ops", "routing", "symbols"]),
    ("routing", &["cabledef", "conndef", "device_boxes", "flow", "frame", "geom", "model", "netlist", "ops", "settings", "symbols", "symlib"]),
    ("routing3d", &["engine", "fluid", "geom", "harness", "issue", "model", "netlist", "panel", "parallel", "parts", "plc_hw", "potentials", "production"]),
    ("field", &["geom", "issue", "model", "netlist", "panel", "parts", "production", "render", "routing3d", "shortest", "structure", "svg", "symbols"]),
    // strips, plugs, tables: the potential shown, passed on through poles (`potentials::potential_at`)
    ("strips", &["frame", "model", "netlist", "parts", "potentials", "symbols", "text"]),
    // the bill of parts: the parts of the devices as the bill of materials counts them (roadmap 2.22)
    ("bill", &["index", "model", "panel", "parts", "strips", "symbols"]),
    // plugs: the tag of a new plug and the released pages of a renamed pin (F08.15)
    ("plugs", &["frame", "model", "netlist", "ops", "parts", "placement_ops", "potentials", "symbols", "text"]),
    ("pinout", &["geom", "issue", "line", "model", "netlist", "parts", "plugs", "potentials", "render", "structure", "svg", "symbols"]),
    // issue, shortest: the routing rules and the search of the ways through the bundle (roadmap 2.42)
    // parts, settings: what its material is counted in, and what of it the bill of materials has (2.42)
    ("harness", &["analysis", "geom", "issue", "model", "netlist", "panel", "parts", "plugs", "production", "routing3d", "settings", "shortest", "symbols"]),
    ("nailboard", &["analysis", "geom", "harness", "model", "render", "svg", "symbols"]),
    // a label shows the data of the part of what it marks (F14.12)
    ("marking", &["index", "model", "netlist", "panel", "parts", "strips", "structure", "xlsx"]),
    // the sizes of the ports and fittings from the parts of the devices (roadmap F17.11)
    ("fluid", &["issue", "model", "netlist", "panel", "parts", "symbols", "wirenum"]),
    ("interruption", &["geom", "model", "properties", "references", "symbols"]),
    ("references", &["frame", "functions", "index", "model", "netlist", "properties", "representation", "structure", "symbols"]),
    ("electrofluid", &["fluid", "index", "issue", "model", "references", "structure", "symbols"]),
    ("process", &["index", "model", "symbols"]),
    ("plc", &["charset", "frame", "letter_codes", "model", "netlist", "parts", "plc_hw", "settings", "symbols", "symlib", "text"]),
    ("plc_hw", &["devdesc", "issue", "model", "ops", "parts", "plc", "properties", "settings"]),
    ("devdesc", &["model", "parts", "xml"]),
    ("lighting", &["installation", "issue", "loads", "model", "panel", "parallel", "parts", "table"]),
    ("installation", &["electrical", "frame", "functions", "geom", "issue", "letter_codes", "loads", "model", "netlist", "ops", "panel", "parts", "protection", "ratings", "rules", "shortcircuit", "sizing", "symbols"]),
    ("grid", &["issue", "model", "panel", "parts", "rules"]),
    ("electrical", &["functions", "model", "netlist", "parts", "potentials", "properties", "protection", "ratings", "sizing"]),
    ("protection", &["electrical", "model", "parts", "sizing", "units"]),
    // ratings: the rated current and power set for a device before those of its part (#1822)
    ("ratings", &["functions", "issue", "loads", "model", "parts", "properties", "protection", "sizing"]),
    // the sizes and sizing tables of the standards; the factor and the cross-sections of IEC are read for their basis
    ("conductors", &["electrical", "model", "parts", "production", "sizing"]),
    // sizing: the pairs of connection points the function definitions declare the current passes (#644)
    ("sizing", &["beyond", "cancel", "conductors", "electrical", "functions", "issue", "model", "netlist", "parts", "potentials", "production", "properties", "ratings", "rules", "symbols", "units", "wirenum"]),
    ("inspection", &["electrical", "functions", "model", "netlist", "parts", "production", "properties", "protection", "rules", "shortcircuit", "sizing", "table", "units", "xlsx"]),
    ("assembly", &["electrical", "issue", "loads", "model", "netlist", "panel", "protection", "shortcircuit", "sizing", "table"]),
    ("section_cut", &["geom", "model", "ops", "symbols"]),
    // beyond: the cables in series behind a protective device
    ("beyond", &["geom", "model", "netlist", "strips", "symbols"]),
    ("shortcircuit", &["beyond", "cancel", "electrical", "issue", "loads", "model", "netlist", "panel", "parts", "production", "protection", "ratings", "rules", "sizing"]),
    ("loads", &["electrical", "functions", "issue", "model", "netlist", "parts", "potentials", "ratings", "rules", "sizing", "symbols"]),
    ("emc", &["electrical", "functions", "issue", "model", "netlist", "parts", "potentials", "routing3d", "rules"]),
    ("safety", &["issue", "model", "parts", "sizing"]),
    ("rules", &["climate", "conductors", "electrical", "functions", "issue", "model", "netlist", "parts", "potentials", "production", "routing3d", "sizing", "symbols"]),
    ("singleline", &["fluid", "geom", "index", "issue", "model", "netlist", "ops", "structure", "symbols"]),
    ("simulation", &["analysis", "cancel", "electrical", "electrofluid", "fluid", "functions", "geom", "issue", "loads", "model", "netlist", "params", "parts", "plc", "potentials", "production", "properties", "protection", "ratings", "render", "sizing", "svg", "symbols", "table", "units", "wirenum"]),
    ("snap_lines", &["geom", "model", "symbols"]),
    ("spatial", &["geom", "graphics", "model", "render"]),
    // cable_selection: what the connections of a cable need of its part (F09.9)
    ("cable_selection", &["cablegen", "model", "netlist", "ops", "parts", "production", "units"]),
    // cable_ends: the ends of the connections of a cable, their devices and structure (F09.6)
    ("cable_ends", &["model", "netlist", "structure", "symbols"]),
    // cable_voltage: the rated voltage of a cable beside the potentials of its connections (F09.10)
    ("cable_voltage", &["issue", "model", "netlist", "potentials", "units"]),
    // shield_symbol: the shields drawn at cable definition lines (F09.2)
    ("shield_symbol", &["cabledef", "issue", "model", "netlist", "shield_point"]),
    // cable_numbering: the devices the connections of a cable join (F09.8)
    ("cable_numbering", &["geom", "letter_codes", "model", "netlist", "ops", "structure"]),
    // core_rules: what a connection asks of its cable core (F09.4)
    ("core_rules", &["cabledef", "cablegen", "geom", "model", "netlist", "ops", "parts", "potentials", "production", "structure"]),
    ("cabledef", &["geom", "issue", "line", "model", "ops", "properties", "props", "structure"]),
    // cablegen: the devices, protective conductors and cross-sections of the connections a cable is made for (F09.7)
    ("cablegen", &["cable_ends", "cabledef", "geom", "model", "netlist", "ops", "potentials", "production", "strips", "structure"]),
    ("structure_boxes", &["device_boxes", "geom", "issue", "model", "ops", "structure", "symbols"]),
    ("structure_edit", &["model", "ops", "structure"]),
    ("conndef", &["geom", "issue", "line", "model", "netlist", "potentials", "wirenum"]),
    ("line", &["model", "netlist", "parts", "potentials"]),
    ("wiring", &["model", "panel", "production"]),
    ("production", &["dxf", "dxf_header", "geom", "model", "netlist", "panel", "parts"]),
    // settings: the currency the prices are put out in (`parts::currency`, roadmap 4.4)
    // `settings`: whether a part placed or assigned brings its required accessories, one rule for every caller;
    // `uuid`: the keys of new accessory lists (F13.4).
    ("parts", &["model", "settings", "symbols", "uuid"]),
    ("tables", &["electrical", "index", "inspection", "line", "model", "netlist", "ops", "panel", "parts", "plc", "plugs", "potentials", "properties", "schema", "sections", "sizing", "strips", "symbols", "wirenum", "xlsx"]),
    ("revision", &["compare", "geom", "graphics", "line", "model", "netlist", "properties", "review", "settings", "structure"]),
    ("review", &["geom", "model", "render", "structure", "symbols", "text"]),
    ("branch", &["archive", "collab", "compare", "engine", "fsys", "model", "props", "storage", "structure"]),
    ("compare", &["block_format", "format_lang", "line", "model", "objectid", "options", "panel", "placements", "properties", "revision", "settings", "structure"]),
    // symlib: the names a parameter can have (2.24)
    ("config", &["line", "macro_boxes", "macro_class", "macros", "model", "ops", "sections", "structure", "symlib"]),
    ("macro_class", &["geom", "macros", "model", "ops", "placements", "properties", "schema", "symbol_inputs", "symlib"]),
    // letter_codes: the letters of a device made from a part (F16.2)
    ("part_devices", &["functions", "letter_codes", "model", "parts", "structure"]),
    ("part_macros", &["macros", "model", "ops", "panel", "parts"]),
    // macros: the baseline of a text of an EPLAN symbol that becomes a text of the page (2.49)
    ("macros", &["device_boxes", "draw", "geom", "line", "macro_boxes", "macro_class", "model", "ops", "properties", "symbols", "symlib"]),
    ("page_templates", &["model", "ops", "structure"]),
    ("subproject", &["model", "objectid", "options", "placements", "properties", "schema", "structure", "symlib"]),
    ("transfer", &["device_boxes", "error_kind", "forms", "frame", "geom", "graphics", "model", "ops", "options", "placements", "properties", "ref_drawing", "references", "schema", "sections", "structure", "subproject", "symlib"]),
    ("graphics", &["document", "geom", "model", "text"]),
    ("grips", &["cabledef", "device_boxes", "geom", "graphics", "model", "symbols"]),
    ("text_fields", &["field", "forms", "geom", "index", "interruption", "line", "model", "netlist", "panel", "potentials", "properties", "props", "render", "symbols", "tables", "text_height"]),
    ("document", &["draw", "frame", "geom", "model", "ops", "render", "symbols"]),
    ("forms", &["frame", "geom", "graphics", "model", "params", "properties", "props", "qr", "render", "revision", "schema", "structure", "symbols", "table", "text", "translation"]),
    ("cover", &["frame", "geom", "model", "ops", "page_templates", "properties", "symbols", "text"]),
    ("report_blocks", &["analysis", "block_format", "ext", "format_lang", "forms", "model", "ops", "properties", "sections", "strips", "structure", "symbols", "table"]),
    ("item_numbers", &["forms", "frame", "functions", "issue", "item_number", "item_schemes", "letter_codes", "model", "page_templates", "panel", "properties", "props", "sort_key", "symbols"]),
    ("testkit", &["analysis", "geom", "issue", "model", "parts", "symbols"]),
    // 6 derived data, checks, reports, registry
    ("analysis", &["changes", "ext", "field", "frame", "harness", "index", "issue", "model", "netlist", "panel", "parallel", "production", "report_queries", "revision", "routing3d", "table"]),
    ("cross_select", &["analysis", "integration", "model", "netlist", "panel", "placements", "plc", "representation", "symbols"]),
    ("checks", &["issue", "model", "options"]),
    ("collected_files", &["document", "fsys", "model", "properties"]),
    ("maintenance", &["checks", "issue", "model", "parts", "planning", "properties", "props", "structure", "translation"]),
    // property_gallery: a plugin adds premade properties (#1813); properties: what a property editor is asked about (F11.2)
    ("ext", &["analysis", "charset", "engine", "interchange", "issue", "model", "options", "params", "properties", "property_gallery", "report_queries", "simulation", "table"]),
    // the issues of an analysis are an area a report can declare (`Area::Issues`, roadmap 2.4 E3);
    // settings: the area of the parts carries the currency of their prices (roadmap 4.4)
    ("report_queries", &["analysis", "ext", "field", "index", "issue", "model", "netlist", "panel", "parts", "production", "properties", "routing3d", "schema", "settings", "table"]),
    ("exporters", &["analysis", "charset", "dxf", "ext", "harness", "interchange", "lighting", "marking", "model", "nailboard", "netlist", "page_select", "params", "pinout", "plc", "plotstyle", "plugs", "production", "render", "revision", "structure", "svg", "table", "translation", "working_sections", "xlsx"]),
    // 7 output and exchange formats
    ("render", &["analysis", "block_format", "cabledef", "conndef", "cover", "device_boxes", "document", "draw", "electrofluid", "export3d", "format_lang", "forms", "frame", "geom", "graphics", "index", "installation", "interruption", "lighting", "macro_boxes", "manufacturing", "model", "modelview", "netlist", "panel", "parts", "potentials", "production", "properties", "props", "ref_drawing", "references", "report_blocks", "review", "revision", "schema", "settings", "structure", "structure_boxes", "symbols", "symlib", "table", "text", "text_height", "translation", "wirenum"]),
    ("plotstyle", &["analysis", "frame", "geom", "graphics", "model", "render", "symbols", "text"]),
    ("svg", &["analysis", "frame", "geom", "model", "ops", "plotstyle", "render", "symbols", "text", "text_height"]),
    ("pdf_comments", &["geom", "model", "pdf", "review"]),
    ("pdf", &["analysis", "document", "forms", "frame", "geom", "model", "page_tree", "plotstyle", "render", "structure", "symbols", "text", "text_height", "ttf"]),
    ("dwg", &["analysis", "dxf", "dxf_import", "frame", "interchange", "model", "panel", "production", "structure"]),
    ("page_select", &["model", "structure"]),
    ("working_sections", &["analysis", "block_format", "ext", "format_lang", "forms", "model", "netlist", "properties", "table"]),
    ("settings_scheme", &["graphics", "model", "settings"]),
    ("macro_boxes", &["engine", "geom", "graphics", "issue", "line", "macro_class", "macros", "model", "netlist", "ops", "placements", "properties", "routing", "structure", "symbol_inputs", "symbols", "symlib"]),
    ("device_boxes", &["geom", "model", "ops", "structure", "symbols"]),
    ("preplanning", &["index", "issue", "macro_class", "macros", "model", "planning", "structure"]),
    ("dxf", &["analysis", "dxf_geometry", "dxf_header", "frame", "geom", "graphics", "model", "ref_drawing", "render", "symbols", "text", "text_height"]),
    ("dxf_import", &["dxf", "dxf_geometry", "frame", "geom", "graphics", "interchange", "model", "ops", "settings", "structure", "symbols", "symlib", "text"]),
    ("dxf_views", &["dxf_geometry", "geom", "parts", "symbols"]),
    ("ref_drawing", &["document", "dxf_geometry", "frame", "geom", "model", "symbols", "zip"]),
    ("dxf_geometry", &["draw", "dxf_header", "geom", "graphics", "model", "symbols", "symlib"]),
    ("epj", &["cabledef", "frame", "geom", "interchange", "line", "macros", "model", "ops", "parts", "routing", "structure", "symbols", "symlib"]),
    ("epr", &["frame", "geom", "installation", "model", "panel", "structure", "symbols", "symlib"]),
    ("visio", &["analysis", "frame", "geom", "model", "ops", "plotstyle", "render", "structure", "symbols", "xml", "zip"]),
    ("export3d", &["document", "model", "panel", "parts", "solidcraft"]),
    ("modelview", &["export3d", "model"]),
    ("kbl", &["analysis", "harness", "model", "netlist", "parts", "plugs", "production", "routing3d", "translation", "xml", "zip"]),
    ("harness_export", &["analysis", "export3d", "harness", "model", "plugs", "production", "wire_way"]),
    ("wire_machines", &["analysis", "charset", "harness_export", "model", "wire_record", "xml"]),
    // wire_record: which wires of the processing list the machines got (F26.8)
    ("wire_record", &["analysis", "harness", "harness_export", "model", "netlist"]),
    // wire_way: how a wire of the list runs: bundles, directions, ducts and paths (F26.8)
    ("wire_way", &["analysis", "harness", "model", "panel", "routing3d"]),
    ("aml", &["devdesc", "interchange", "model", "netlist", "objectid", "parts", "plc", "plc_hw", "xml"]),
    ("kicad", &["analysis", "device_boxes", "draw", "frame", "geom", "model", "netlist", "ops", "parts", "sexpr", "symbols", "symlib", "zip"]),
    ("symbol_svg", &["dxf", "dxf_geometry", "geom", "graphics", "model", "render", "symbols", "symlib", "text", "text_height"]),
    ("title_block_svg", &["dxf_geometry", "forms", "frame", "geom", "graphics", "model", "render", "symbol_svg", "symbols", "text"]),
    ("symbol_image", &["geom", "graphics", "model", "symbol_svg", "symbols", "symlib"]),
    ("freecad", &["export3d", "model", "panel", "xml", "zip"]),
    ("solidcraft", &["zip"]),
    ("integration", &["analysis", "cross_select", "freecad", "interchange", "issue", "kicad", "model", "netlist", "objectid", "panel", "parts", "structure", "wiring"]),
    // 8 project files, sharing, verification
    // the terminal strips, plugs, PLC cards, connections and macro boxes a working section keeps (roadmap 2.39 PR 8)
    ("collab", &["checks", "engine", "error_kind", "inspection", "macro_boxes", "macro_class", "macros", "model", "netlist", "ops", "options", "panel", "placements", "plc", "properties", "report_blocks", "review", "routing3d", "sort_key", "strips", "structure", "symlib", "tables", "wirenum", "working_sections"]),
    ("archive", &["analysis", "document", "error_kind", "ext", "fsys", "model", "pdf", "storage", "zip"]),
    ("storage", &["archive", "document", "error_kind", "finite", "format_lang", "fsys", "model", "objectid", "options", "parallel", "phases", "properties", "schema"]),
    ("store", &["archive", "changes", "engine", "error_kind", "finite", "fsys", "model", "parallel", "phases", "storage", "uuid", "working_copy", "zip"]),
    ("object_history", &["compare", "engine", "fsys", "model", "revision", "store"]),
    ("merge_check", &["allocation", "engine", "model", "netlist", "ops", "placements", "storage", "store", "structure", "wirenum"]),
    ("seen_file", &["archive", "engine", "error_kind", "fsys"]),
    // a batch over a project folder is a step of its history, made by a registered working copy
    ("projects", &["archive", "engine", "error_kind", "fsys", "index", "issue", "model", "properties", "revision", "signoff", "storage", "store", "uuid", "verify", "working_copy"]),
    ("project_copy", &["archive", "model", "projects", "store"]),
    ("restore", &["archive", "fsys", "project_copy", "store"]),
    // a copy made by a program is judged by the gate of the sign-offs, and takes the journal along
    ("rescue", &["archive", "engine", "error_kind", "fsys", "model", "projects", "signoff", "storage", "store"]),
    ("numbers", &["issue", "model"]),
    ("share", &["archive", "model", "parts"]),
    // project_wizard: the rated bars of the panel layout, which the sizing of the wires leaves alone (#2779)
    ("project_wizard", &["geom", "grid", "model", "panel", "parts", "potentials", "sample", "sections", "shortcircuit", "sizing", "structure"]),
    ("design_spec", &["geom", "model", "ops", "parts", "potentials", "project_templates", "sample", "structure", "symbols", "transfer", "xlsx"]),
    ("project_templates", &["archive", "config", "formula", "geom", "model", "panel", "parts", "potentials", "sample", "simulation", "structure", "uuid"]),
    ("verify", &["analysis", "issue", "macro_class", "model", "objectid", "options", "placements", "properties", "structure", "symbols"]),
    ("working_copy", &["fsys", "issue", "model", "objectid"]),
    // sample: the rated bars of the panel layout, which the sizing of the wires leaves alone (#2779)
    ("sample", &["checks", "config", "electrofluid", "geom", "harness", "installation", "issue", "lighting", "line", "macro_class", "macros", "model", "netlist", "ops", "options", "panel", "parts", "pinout", "potentials", "properties", "ref_drawing", "review", "revision", "sections", "shortcircuit", "simulation", "sizing", "structure", "symbols", "wirenum"]),
];

#[test]
fn core_modules_respect_the_layer_rules() {
    let deps = core_module_dependencies();
    let mut violations = Vec::new();
    for (module, allowed) in CORE_RULES {
        let Some(found) = deps.get(*module) else {
            violations.push(format!("{module}: no such module in openecraft-core (update CORE_RULES)"));
            continue;
        };
        for dep in found {
            if !allowed.contains(&dep.as_str()) {
                violations.push(format!("{module} must not refer to crate::{dep}"));
            }
        }
    }
    assert!(violations.is_empty(), "layer rule violations in openecraft-core (see docs/architecture.md):
{}", violations.join("
"));
}

/// The rules among the modules of `openecraft-base`, which the compiler does not enforce
/// (it only keeps them from referring to core): each refers to the modules listed, nothing
/// else. Modules without an entry refer to none.
const BASE_RULES: &[(&str, &[&str])] = &[("format_lang", &["units"]), ("finite", &["limits"]), ("formula", &["format_lang"]), ("import_conversion", &["format_lang"]), ("parallel", &["cancel"]), ("params", &["error_kind", "limits"]), ("table", &["format_lang", "params"]), ("tag_format", &["format_lang"]), ("wallscan", &["raster"]), ("xlsx", &["format_lang", "xml", "zip"])];

#[test]
fn base_modules_respect_their_rules() {
    let deps = base_module_dependencies();
    let mut violations = Vec::new();
    for (module, found) in &deps {
        let allowed: &[&str] = BASE_RULES.iter().find(|(m, _)| m == module).map_or(&[], |(_, a)| a);
        violations.extend(found.iter().filter(|d| !allowed.contains(&d.as_str())).map(|d| format!("{module} must not refer to crate::{d}")));
    }
    for (module, _) in BASE_RULES {
        assert!(deps.contains_key(*module), "{module}: no such module in openecraft-base (update BASE_RULES)");
    }
    assert!(violations.is_empty(), "layer rule violations in openecraft-base (see docs/architecture.md):\n{}", violations.join("\n"));
}

/// What the modules of `openecraft-formats` take from `openecraft-core` (by name) and from each
/// other (`crate::name`). They draw and write what core holds, so they sit above it: core
/// never refers back.
const FORMATS_RULES: &[(&str, &[&str])] = &[
    ("eplan_symbols", &["charset"]),
    ("export3d", &["analysis", "document", "export3d", "harness_export", "lighting", "model", "panel", "parts", "render", "sample", "solidcraft"]),
    ("exporters", &["analysis", "charset", "collected_files", "crate::export3d", "crate::page_files", "crate::page_image", "dxf", "exporters", "ext", "frame", "model", "page_select", "params", "ref_drawing", "render", "svg"]),
    ("ifc_properties", &["analysis", "params", "tables"]),
    ("importers", &["crate::eplan_symbols", "crate::ifc_properties", "exporters", "zip"]),
    ("page_files", &["collected_files", "forms", "frame", "model", "page_tree", "projects", "properties", "structure", "zip"]),
    ("page_image", &["analysis", "crate::page_files", "model", "plotstyle", "svg"]),
    ("simulation", &["analysis", "model", "simulation"]),
];

#[test]
fn format_modules_respect_their_rules() {
    let deps = formats_module_dependencies();
    let mut violations = Vec::new();
    for (module, found) in &deps {
        let allowed: &[&str] = FORMATS_RULES.iter().find(|(m, _)| m == module).map_or(&[], |(_, a)| a);
        violations.extend(found.iter().filter(|d| !allowed.contains(&d.as_str())).map(|d| format!("{module} must not refer to {d}")));
    }
    for (module, _) in FORMATS_RULES {
        assert!(deps.contains_key(*module), "{module}: no such module in openecraft-formats (update FORMATS_RULES)");
    }
    assert!(violations.is_empty(), "layer rule violations in openecraft-formats (see docs/architecture.md):\n{}", violations.join("\n"));
}

/// A server that draws nothing builds without the drawing and exchange formats: the
/// manifest of `openecraft-core` names none of the crates that hold them.
#[test]
fn core_does_not_depend_on_the_heavy_formats() {
    let manifest = std::fs::read_to_string(root().join("crates/openecraft-core/Cargo.toml")).unwrap();
    let normal = manifest.split("[dev-dependencies]").next().unwrap();
    for heavy in ["acadrust", "png", "epaint_default_fonts", "openecraft-fonts", "openecraft-jt", "openecraft-xt", "openecraft-formats"] {
        assert!(!normal.lines().any(|l| l.trim_start().starts_with(&format!("{heavy} "))), "openecraft-core depends on {heavy}");
    }
}

/// `openecraft-analysis` sits directly above core and takes only what core takes itself
/// (the texts and the part model) and the crate whose settings its built-in check
/// `integration` checks: it holds the built-in registries and everything that needs them.
#[test]
fn analysis_depends_only_on_core() {
    let manifest = std::fs::read_to_string(root().join("crates/openecraft-analysis/Cargo.toml")).unwrap();
    let normal = manifest.split("[dev-dependencies]").next().unwrap();
    let deps: Vec<&str> = normal.split("[dependencies]").nth(1).unwrap().lines().filter_map(|l| l.split(" =").next().filter(|_| l.contains('='))).collect();
    assert_eq!(deps, ["openecraft-core", "openecraft-i18n", "openecraft-parts", "openecraft-integration"], "openecraft-analysis may depend on openecraft-core, -i18n, -parts and -integration only");
}

#[test]
fn base_modules_are_declared_in_openecraft_base_and_not_in_core() {
    let base_lib = std::fs::read_to_string(root().join("crates/openecraft-base/src/lib.rs")).unwrap();
    let core_lib = std::fs::read_to_string(core_src().join("lib.rs")).unwrap();
    let modules = base_modules();
    assert!(modules.len() >= 16, "base modules not found in the lib.rs of openecraft-core");
    for m in &modules {
        assert!(base_lib.contains(&format!("pub mod {m};")), "{m} is not declared in openecraft-base");
        assert!(!core_lib.contains(&format!("pub mod {m};")), "{m} is declared in core and re-exported");
        assert!(!core_src().join(format!("{m}.rs")).exists(), "{m}.rs is left in openecraft-core");
    }
}

#[test]
fn crate_references_are_parsed_from_paths_and_lists() {
    let refs = crate_references("use crate::geom::P;
use crate::{model, netlist::Netlist, self};
let x = crate::panel::snap(1.0);");
    let v: Vec<&str> = refs.iter().map(String::as_str).collect();
    assert_eq!(v, ["geom", "model", "netlist", "panel"]);
}

/// The editor names core modules as `openecraft_core::…` instead of re-exporting
/// them as `crate::…`, so that UI code and model code stay distinguishable.
#[test]
fn the_editor_names_core_modules_explicitly() {
    let main = std::fs::read_to_string(root().join("openecraft/src/main.rs")).unwrap();
    let offending: Vec<&str> = main.lines().filter(|l| l.trim_start().starts_with("use openecraft_core::") || l.trim_start().starts_with("pub use openecraft_core::")).collect();
    assert!(offending.is_empty(), "main.rs must not re-export core modules:
{}", offending.join("
"));
}

/// The crates `openecraft/Cargo.toml` names only for their features (the comments there).
const NAMED_FOR_FEATURES: &[&str] = &["cc", "digest", "displaydoc", "futures-channel", "futures-core", "futures-sink", "serde_core", "time"];
/// Those it names for Windows alone.
const NAMED_FOR_FEATURES_ON_WINDOWS: &[&str] = &["windows-sys"];

/// The lines of `cargo tree`: depth, crate with its version, features. `None` where the
/// crates of the whole workspace are not downloaded; every other failure fails the test.
fn cargo_tree(args: &[&str]) -> Option<Vec<(usize, String, String)>> {
    let mut cargo = std::process::Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()));
    let out = cargo.current_dir(root()).args(["tree", "--locked", "--offline", "--prefix", "depth", "-f", "{p}|{f}|"]).args(args).output().expect("cargo starts");
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("failed to download") && stderr.contains("--offline was specified"), "cargo tree {args:?} failed:\n{stderr}");
        return None;
    }
    let line = |l: &str| {
        let digits = l.bytes().take_while(u8::is_ascii_digit).count();
        let (krate, features) = l[digits..].split_once('|')?;
        Some((l[..digits].parse().ok()?, krate.to_string(), features.split('|').next()?.to_string()))
    };
    Some(String::from_utf8(out.stdout).unwrap().lines().filter_map(line).collect())
}

/// `cargo build -p openecraft` takes these crates from a build of the workspace, with
/// everything compiled on top of them, only while their features are the same in both.
/// Only the crates of the lists are compared: another crate whose features differ is not
/// noticed, nor a feature the editor alone still turns on, as it is a member itself.
#[test]
fn the_crates_named_for_their_features_have_those_of_the_workspace() {
    let editor = cargo_tree(&["-p", "openecraft", "-e", "normal,build"]);
    let workspace = cargo_tree(&["--workspace", "-e", "normal,build,dev"]);
    let (Some(editor), Some(workspace)) = (editor, workspace) else {
        eprintln!("not checked: the crates of the whole workspace are not downloaded");
        return;
    };
    let on_windows = if cfg!(windows) { NAMED_FOR_FEATURES_ON_WINDOWS } else { &[] };
    let expected: BTreeSet<&str> = NAMED_FOR_FEATURES.iter().chain(on_windows).copied().collect();
    let name = |krate: &str| krate.split(' ').next().unwrap_or_default().to_string();
    let direct: Vec<_> = editor.iter().filter(|(depth, krate, _)| *depth == 1 && expected.contains(name(krate).as_str())).collect();
    let found: BTreeSet<String> = direct.iter().map(|(_, krate, _)| name(krate)).collect();
    assert!(found.iter().map(String::as_str).eq(expected.iter().copied()), "openecraft/Cargo.toml names {found:?}, the lists here {expected:?}");
    for (_, krate, features) in direct {
        let same = workspace.iter().any(|(_, k, f)| k == krate && f == features);
        let others: BTreeSet<&str> = workspace.iter().filter(|(_, k, _)| k == krate).map(|(_, _, f)| f.as_str()).collect();
        assert!(same, "{krate} has the features {features} for the editor and {others:?} in the workspace: name the missing ones in openecraft/Cargo.toml");
        let needed = editor.iter().any(|(depth, k, _)| *depth > 1 && k == krate);
        assert!(needed, "only openecraft/Cargo.toml names {krate}: remove it there and here, or name the version the other crates use");
    }
}

/// Text files of the repository have no UTF-8 byte order mark: tools reading the
/// manifests or sources (TOML parsers, scripts) need not cope with one.
#[test]
fn text_files_have_no_byte_order_mark() {
    let mut files: Vec<PathBuf> = vec![root().join("Cargo.toml")];
    for dir in source_dirs() {
        let krate = dir.parent().unwrap().to_path_buf();
        files.push(krate.join("Cargo.toml"));
        files.extend(rust_files(&dir));
    }
    for f in ["README.md", "AGENTS.md", ".claude/launch.json"] {
        files.push(root().join(f));
    }
    let marked: Vec<String> = files.iter().filter(|f| std::fs::read(f).is_ok_and(|b| b.starts_with(b"\xef\xbb\xbf"))).map(|f| display(f)).collect();
    assert!(marked.is_empty(), "remove the byte order mark of {marked:?}");
}

/// `mkdir` fails on a directory of the checkout, and a shared one would add its files to
/// the release.
#[test]
fn the_release_workflow_collects_files_in_a_new_directory() {
    let workflow = std::fs::read_to_string(root().join(".github/workflows/release.yml")).unwrap();
    let dirs: Vec<&str> = workflow.lines().filter_map(|l| l.trim().strip_prefix("mkdir ")).collect();
    assert!(!dirs.is_empty(), "no mkdir found in the release workflow");
    for dir in dirs {
        assert!(!root().join(dir).exists(), "{dir} is a directory of the checkout");
    }
}

/// CI compiles the programs once per platform and the pages once; the packages and the
/// Docker images take those builds. The images replace the stages of the Dockerfile
/// that compile with a folder the job `docker` lays out as these stages leave it.
#[test]
fn ci_compiles_once_and_the_images_take_its_builds() {
    let read = |path: &str| std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}")).replace("\r\n", "\n");
    let ci = read(".github/workflows/ci.yml");
    let dockerfile = read("installer/docker/Dockerfile");
    assert!(!ci.contains("cargo build"), "ci.yml compiles through the build scripts");
    for (script, programs) in [
        ("installer\\windows\\build.ps1", "installer\\windows\\build.ps1 -Programs"),
        ("installer/linux/build.sh", "installer/linux/build.sh programs"),
        ("installer/macos/build.sh", "installer/macos/build.sh programs"),
    ] {
        assert_eq!(ci.matches(programs).count(), 1, "ci.yml builds the programs of {script} once");
        assert!(ci.matches(script).count() > 1, "ci.yml packages with {script}");
    }
    let stages = ["build", "web-compressed", "website-build"];
    for stage in stages {
        assert!(dockerfile.contains(&format!(" AS {stage}\n")), "Dockerfile: stage {stage}");
        assert!(ci.contains(&format!("build-contexts: {stage}=${{{{ runner.temp }}}}/docker\n")), "ci.yml replaces {stage}");
    }
    let mut copies = 0;
    for line in dockerfile.lines() {
        let Some((stage, rest)) = line.strip_prefix("COPY --from=").and_then(|rest| rest.split_once(' ')) else { continue };
        if !stages.contains(&stage) {
            continue;
        }
        let source = rest.split(' ').next().unwrap();
        let folder = match source.strip_suffix('/') {
            Some(folder) => folder,
            None => &source[..source.rfind('/').unwrap()],
        };
        assert!(ci.contains(&format!("path: ${{{{ runner.temp }}}}/docker{folder}\n")), "ci.yml lays out {folder} for {line}");
        copies += 1;
    }
    assert_eq!(copies, 6, "the images copy the servers, the licenses and three web folders");
}

/// `snap pack` refuses licenses missing in the list of snapd, which fails the release.
#[test]
fn the_snap_names_only_licenses_snapd_knows() {
    let manifest = std::fs::read_to_string(root().join("installer/linux/snap/snapcraft.yaml")).unwrap();
    let license = manifest.lines().find(|l| l.starts_with("license:")).expect("license of the snap");
    for unknown in ["Ubuntu-font-1.0", "Bitstream-Vera"] {
        assert!(!license.contains(unknown), "snapd does not know {unknown}");
    }
}

/// The legal notice of an operator has the same fields and variables wherever it is
/// set: the website, the web editor, both servers and their Docker images.
#[test]
fn the_legal_notice_is_set_the_same_way_everywhere() {
    let read = |path: &str| std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}")).replace("\r\n", "\n");
    let config = read("openecraft/config.js");
    let website = read("website/src/links.rs");
    let dockerfile = read("installer/docker/Dockerfile");
    let editor_image = dockerfile.split("AS editor-web").nth(1).and_then(|rest| rest.split("\nFROM ").next()).expect("the image of the web editor");
    let compose = read("installer/docker/compose.yaml");
    let examples = [read("parts-server/parts-server.example.toml"), read("project-server/project-server.example.toml")];
    let docs = [read("docs/installation.md"), read("docs/parts-server.md"), read("docs/project-server.md")];
    for (name, variable) in openecraft_parts::legal::FIELDS {
        assert!(config.contains(&format!("\n        {name}: \"")), "openecraft/config.js: {name}");
        assert!(config.contains(variable), "openecraft/config.js names {variable}");
        assert!(website.contains(&format!("(\"{name}\", \"{variable}\")")), "website/src/links.rs: {name}");
        assert!(editor_image.contains(&format!("{variable}=")), "Dockerfile, editor-web: {variable}");
        assert!(compose.contains(&format!("  {variable}: ${{{variable}:-}}")), "compose.yaml: {variable}");
        for example in &examples {
            assert!(example.contains(&format!("\n# {name} = \"")), "example configuration: {name}");
            assert!(example.contains(variable.trim_start_matches("OPENECRAFT_LEGAL")), "example configuration: {variable}");
        }
        for text in &docs {
            assert!(text.contains(variable), "the documentation names {variable}");
        }
    }
    assert_eq!(compose.matches("<<: *legal").count(), 4, "every service of compose.yaml takes the legal notice");
    // The page of the web editor loads the settings before the editor starts; its
    // images write them at every start.
    let page = read("openecraft/index.html");
    assert!(page.contains("rel=\"copy-file\" href=\"config.js\"") && page.contains("<script src=\"config.js\"></script>"));
    let manager = read("parts-manager/index.html");
    assert!(manager.contains("rel=\"copy-file\" href=\"../openecraft/config.js\"") && manager.contains("<script src=\"config.js\"></script>"));
    assert!(editor_image.contains("installer/docker/website-config.sh /docker-entrypoint.d/"));
    assert!(read("installer/docker/editor-web.conf").contains("location = /config.js {\n        alias /tmp/openecraft/config.js;"));
    assert!(read("installer/docker/website.conf").contains("location = /editor/config.js {\n        alias /tmp/openecraft/config.js;"));
}

/// Real bypasses of an operation in a source text, not counting comments and the definitions of the functions
/// counted (the write guard, `docs/roadmap/plans/2-3-operations.md`, D-R3). A real bypass writes the open project
/// outside an engine step, so that its change would be found only by comparing the whole project. Counted are the
/// places that hand the open project out for such a write (`legacy_mut()`, `plugins_and_project()` of the command line,
/// `edit_in_next_revision`), the test setup that records its write as ops (`test_edit()`, `Session::edit`: only tests may
/// use it), the built-in and external commands without a context body (`Spec` entries, `Registry::command`) and the
/// comparisons (`track`, `track_as`, `amend`). `&mut Project` parameters are not counted: they run inside `Ctx::edit`
/// or a command, so they are plumbing.
fn write_sites(text: &str) -> usize {
    let mut n = 0;
    for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
        // The open project handed out for a write that the next commit finds by comparison.
        for name in ["legacy_mut", "plugins_and_project", "edit_in_next_revision", "test_edit"] {
            if !line.contains(&format!("fn {name}")) {
                n += line.matches(&format!("{name}(")).count();
            }
        }
        // `Session::edit` (the tests of the editor and the command line) takes the origin or the name of the step
        // first. `Ctx::edit` takes the function alone and is an engine step.
        n += line.split(".edit(").skip(1).filter(|args| more_than_one_argument(args)).count();
        // The comparisons: the change of everything written before is found by them.
        n += [".track(", ".track_as(", ".amend("].iter().map(|m| line.matches(m).count()).sum::<usize>();
        n += commands_without_context(line);
    }
    n
}

/// Commands without a context body on a line: `Spec` entries of a `COMMANDS` table (not
/// `CtxSpec`) and registrations by `Registry::command` (not the lookup `Plugins::command(name)`,
/// which has one argument).
fn commands_without_context(line: &str) -> usize {
    let mut n = 0;
    if !line.contains("struct Spec") {
        let mut rest = line;
        while let Some(i) = rest.find("Spec") {
            let before = rest[..i].chars().next_back();
            let after = rest[i + 4..].trim_start();
            n += usize::from(!before.is_some_and(|c| c.is_alphanumeric() || c == '_') && after.starts_with('{'));
            rest = &rest[i + 4..];
        }
    }
    if !line.contains("fn command") {
        n += line.split(".command(").skip(1).filter(|args| more_than_one_argument(args)).count();
    }
    n
}

/// Whether the arguments after an opening parenthesis hold a comma outside brackets, or continue
/// on the next line (taken as more than one).
fn more_than_one_argument(args: &str) -> bool {
    let mut depth = 0i32;
    for c in args.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => return false,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => return true,
            _ => {}
        }
    }
    args.trim().is_empty()
}

/// Methods of a source text that take `&mut self` and name `mut Project` in their signature (up
/// to its brace or semicolon): whatever their visibility and however the signature wraps. Free
/// functions that take a `&mut Project` are plumbing and not listed.
fn project_handouts(text: &str) -> Vec<String> {
    let text = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    let mut out = Vec::new();
    let mut rest = text.as_str();
    while let Some(i) = rest.find("fn ") {
        let before = rest[..i].chars().next_back();
        rest = &rest[i + 3..];
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let signature = &rest[..rest.find(['{', ';']).unwrap_or(rest.len())];
        if signature.contains("&mut self") && signature.contains("mut Project") {
            out.push(signature.split(['<', '(']).next().unwrap_or_default().trim().to_string());
        }
    }
    out
}

/// The session crate and the command line's session hand the open project out for writing only
/// through the test setup the write guard counts: a new handout (`fn project_mut(&mut self) -> &mut
/// Project`, also `pub(crate)`, in a child module or over several lines) would bypass it.
#[test]
fn the_open_project_is_handed_out_only_through_counted_functions() {
    let sample = "impl S {\n    pub(crate) fn project_mut(\n        &mut self,\n    ) -> &mut Project {\n    fn helper(p: &mut Project) {}\n    // fn old(&mut self) -> &mut Project {\n    pub fn legacy_mut(&mut self) -> &mut Project {\n";
    assert_eq!(project_handouts(sample), ["project_mut", "legacy_mut"]);
    let counted = ["edit"];
    let files: Vec<PathBuf> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && !is_test_support(p) && (display(p).starts_with("crates/openecraft-session/src/") || display(p).starts_with("cli/src/session")))
        .collect();
    assert!(files.iter().any(|p| display(p) == "cli/src/session.rs"), "the command line's session not found");
    let support = all_rust_files().into_iter().filter(|p| is_test_support(p)).map(|p| display(&p)).collect::<Vec<_>>();
    assert_eq!(support, ["crates/openecraft-session/src/session/test_support.rs"], "test setup lives in one module");
    let declared = std::fs::read_to_string(root().join("crates/openecraft-session/src/session.rs")).unwrap().replace("\r\n", "\n");
    assert!(declared.contains("#[cfg(any(test, feature = \"test-support\"))]\nmod test_support;"), "the test setup is compiled for tests only");
    for path in files {
        for name in project_handouts(&std::fs::read_to_string(&path).unwrap()) {
            assert!(counted.contains(&name.as_str()), "{}: `{name}` hands out the open project; write through an operation or count it in `write_sites`", display(&path));
        }
    }
}

/// The lines `<path> <count>` of the ratchet file `file` (named in the panics).
fn listed_writes(list: &str, file: &str) -> BTreeMap<String, usize> {
    list.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (path, count) = l.rsplit_once(char::is_whitespace).unwrap_or_else(|| panic!("{file}: `{l}` is not `<path> <count>`"));
            (path.trim_end().to_string(), count.parse().unwrap_or_else(|_| panic!("{file}: `{l}` has no count")))
        })
        .collect()
}

/// What differs between the sites found and the list: new sites, and counts that fell.
fn ratchet_problems(found: &BTreeMap<String, usize>, listed: &BTreeMap<String, usize>) -> Vec<String> {
    let mut problems = Vec::new();
    for (path, &n) in found {
        match listed.get(path) {
            None => problems.push(format!("{path}: {n} write(s) that bypass an operation, not on the list: write through typed ops (`Session::edit_ops`) or a command with a context body (`CtxSpec`, `Ctx::edit`) instead")),
            Some(&l) if n > l => problems.push(format!("{path}: {n} write sites, {l} listed: do not add writes that bypass an operation")),
            Some(&l) if n < l => problems.push(format!("{path}: only {n} write sites, {l} listed: lower the count in the list to {n}")),
            _ => {}
        }
    }
    for (path, &l) in listed {
        if !found.contains_key(path) {
            problems.push(format!("{path}: no write sites left, {l} listed: remove the line from the list"));
        }
    }
    problems
}

/// A module of test setup, compiled only for tests (`#[cfg(any(test, feature = "test-support"))]`): it may write the
/// open project as tests do (`openecraft-session`'s `session/test_support.rs`).
fn is_test_support(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()) == Some("test_support.rs")
}

/// No write bypasses an operation: every change of the open project is a step of typed ops (plan 2.3).
#[test]
fn no_write_bypasses_an_operation() {
    let found: Vec<String> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && !is_test_support(p))
        .map(|p| (display(&p), write_sites(&std::fs::read_to_string(&p).unwrap())))
        .filter(|(_, n)| *n > 0)
        .map(|(path, n)| format!("{path}: {n} write(s) that bypass an operation: write through typed ops (`Session::edit_ops`, `edit_typed`) or a command with a context body (`CtxSpec`, `Ctx::edit`) instead"))
        .collect();
    assert!(found.is_empty(), "write guard:\n{}", found.join("\n"));
}

/// The scanner sees every built-in command without a context body: as many `Spec` entries and
/// `Registry::command` registrations as the built-in plugins have such commands (none left).
#[test]
fn the_write_guard_counts_every_command_without_a_context_body() {
    let found: usize = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && display(p).starts_with("crates/openecraft-api/src/builtin"))
        .map(|p| std::fs::read_to_string(&p).unwrap().lines().filter(|l| !l.trim_start().starts_with("//")).map(commands_without_context).sum::<usize>())
        .sum();
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let registered = plugins.commands().filter(|c| c.ctx.is_none()).count();
    assert_eq!(found, registered, "commands without a context body: {registered} registered, {found} counted");
}

#[test]
fn the_write_guard_counts_every_bypass() {
    // Parameters, `Ctx::edit`, typed ops and lookups are no bypass.
    let plumbing = "fn a(p: &mut Project) {}\nfn e<'a>(p: &'a mut Project) {}\nctx.edit(|p| f(p, 1))?;\nctx.edit(core_fn)?;\nctx.edit(|p| {\nc.on_pages(&x).edit(move |p| g(p))?;\nsession.edit_ops(Origin::Editor, \"x\", ops)?;\npub static CTX: &[CtxSpec] = &[CtxSpec { name: \"x\" }];\nlet c = plugins.command(name);\nh.track_ops(prj, ops, \"x\");";
    assert_eq!(write_sites(plumbing), 0);
    let definitions = "pub fn test_edit(&mut self) -> TestEdit<'_> {\npub fn legacy_mut(&mut self) -> &mut Project {\npub fn plugins_and_project(&mut self) -> (&Plugins, Option<&mut Project>) {\npub struct Spec {\npub fn command(&mut self, name: impl Into<String>, help: Text, params: Vec<Param>, run: F) -> &mut Self {\npub fn edit_in_next_revision<R>(&mut self, origin: Origin) -> R {";
    assert_eq!(write_sites(definitions), 0);
    let bypasses = [
        "self.session.prj.legacy_mut().x = 1;",
        "s.legacy_mut()?.scatter_ids();",
        "session.edit(Origin::Editor, \"x\", |p| f(p));",
        "s.edit(\"x\", |p| f(p))?;",
        "let r = self.session.edit(",
        "self.session.edit_in_next_revision(origin, \"x\", &r, &d, |p| f(p))",
        "let (plugins, prj) = session.plugins_and_project();",
        "    Spec {",
        "pub static C: &[Spec] = &[Spec{ name: \"x\" }];",
        "reg.command(\"x\", tr_const!(\"X\"), vec![], |prj, _| Ok(f(prj)));",
        "reg.command(",
        "h.track(prj, true);",
        "history.track_as(prj, true, &command.name);",
        "self.history.amend(&self.prj);",
        "s.prj.test_edit().info.name = x;",
        "// s.legacy_mut()",
    ];
    assert_eq!(bypasses.map(write_sites), [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0]);
}

/// The ratchets of the text writes below fail a site off their list and a count that fell.
#[test]
fn a_ratchet_fails_a_new_site_and_a_stale_count() {
    let listed = listed_writes("# comment\na.rs 2\nb.rs 1\n", "structure_text.txt");
    let found = BTreeMap::from([("a.rs".to_string(), 3), ("b.rs".to_string(), 1), ("new.rs".to_string(), 1)]);
    let problems = ratchet_problems(&found, &listed);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].starts_with("a.rs") && problems[1].starts_with("new.rs"));
    let fallen = ratchet_problems(&BTreeMap::from([("a.rs".to_string(), 1)]), &listed);
    assert_eq!(fallen.len(), 2, "{fallen:?}");
    assert!(fallen[0].contains("lower the count") && fallen[1].starts_with("b.rs"));
    assert!(ratchet_problems(&BTreeMap::from([("a.rs".to_string(), 2), ("b.rs".to_string(), 1)]), &listed).is_empty());
}

/// The ratchet of the tag texts (`structure_text.txt`, plan 2.2 decision 6): the text of a
/// device tag is derived from its name row, set through the setters of the holder
/// (`SymbolInst::set_tag`); `.tag = …` assignments are counted per file (of every holder of a
/// field `tag`, `&mut x.tag` and `x.tag.clear()` count too; the own tags of cables and harnesses, which stay texts, are on the list).
const TAG_TEXT_WRITES: &str = include_str!("structure_text.txt");

/// Writes to `x.tag` of a source text, not counting comments: assignments, `&mut x.tag`
/// (a reference that is written through) and `x.tag.clear()` / `push_str(…)` / `push(…)`.
fn tag_text_writes(text: &str) -> usize {
    field_text_writes(text, ".tag", true)
}

/// Writes to the text field `field` (`.tag`, `.cable`) of a source text; `&mut x.field` counts
/// when `count_borrowed` is set. An element of a tuple that is assigned (`(w.cable, w.core) = …`)
/// and `+=` count as assignments, the methods of `String` that change it as edits.
fn field_text_writes(text: &str, field: &str, count_borrowed: bool) -> usize {
    const EDITS: [&str; 14] = [
        ".clear(", ".push_str(", ".push(", ".insert(", ".insert_str(", ".truncate(", ".retain(", ".replace_range(", ".drain(", ".extend(", ".pop(",
        ".remove(", ".make_ascii_uppercase(", ".make_ascii_lowercase(",
    ];
    let mut n = 0;
    for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
        let mut at = 0;
        while let Some(i) = line[at..].find(field) {
            let i = at + i;
            at = i + field.len();
            let after = &line[at..];
            if after.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let after = after.trim_start_matches(' ');
            let holder = line[..i].trim_end_matches(|c: char| c.is_alphanumeric() || "_.[]".contains(c));
            let assigned = (after.starts_with('=') && !after.starts_with("==")) || after.starts_with("+=") || in_assigned_tuple(line, i, at);
            let borrowed = count_borrowed && holder.ends_with("&mut ");
            let edited = EDITS.iter().any(|m| after.starts_with(m));
            n += usize::from(assigned || borrowed || edited);
        }
    }
    n
}

/// Whether `line[start..end]` is an element of a tuple on the left of `=`: `(a.x, b) = …`.
fn in_assigned_tuple(line: &str, start: usize, end: usize) -> bool {
    let element = |c: char| c.is_alphanumeric() || " _.,[]".contains(c);
    let before = &line[..start];
    let Some(open) = before.rfind('(') else { return false };
    if !before[open + 1..].chars().all(element) {
        return false;
    }
    let rest = &line[end..];
    let Some(close) = rest.find(')') else { return false };
    if !rest[..close].chars().all(element) || !(before[open + 1..].contains(',') || rest[..close].contains(',')) {
        return false;
    }
    let after = rest[close + 1..].trim_start();
    after.starts_with('=') && !after.starts_with("==")
}

#[test]
fn tag_texts_are_set_through_setters_and_the_rest_is_on_the_list() {
    let found: BTreeMap<String, usize> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && !fills_its_own_model(p))
        .map(|p| (display(&p), tag_text_writes(&std::fs::read_to_string(&p).unwrap())))
        .filter(|(_, n)| *n > 0)
        .collect();
    let problems = ratchet_problems(&found, &listed_writes(TAG_TEXT_WRITES, "structure_text.txt"));
    assert!(problems.is_empty(), "tag text guard (openecraft/src/conventions/structure_text.txt): set a symbol's tag with `set_tag`, other holders count down as they get setters:\n{}", problems.join("\n"));
}

#[test]
fn the_tag_text_guard_counts_assignments_only() {
    assert_eq!(tag_text_writes("s.tag = x;\nif a.tag == b {}\n// c.tag = 1\nlet d = e.tag.clone();\nf.tag=g;"), 2);
}

/// The ratchet of the cable texts (`cable_text.txt`, plan 2.2b PR 3): the cable a wire, a connection
/// definition or a cable definition names is derived from the row of its cable (`Cable::id`), set
/// through `set_cable`; `.cable = …`, `&mut x.cable` (a text field) and `x.cable.clear()` are
/// counted per file. What is left are the setters themselves and the side tables of the next pull
/// request (routes, accessories, bus connections).
const CABLE_TEXT_WRITES: &str = include_str!("cable_text.txt");

#[test]
fn cable_texts_are_set_through_setters_and_the_rest_is_on_the_list() {
    let found: BTreeMap<String, usize> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && !fills_its_own_model(p))
        .map(|p| (display(&p), field_text_writes(&std::fs::read_to_string(&p).unwrap(), ".cable", true)))
        .filter(|(_, n)| *n > 0)
        .collect();
    let problems = ratchet_problems(&found, &listed_writes(CABLE_TEXT_WRITES, "cable_text.txt"));
    assert!(problems.is_empty(), "cable text guard (openecraft/src/conventions/cable_text.txt): set the cable of a wire, connection or cable definition with `set_cable`, other holders count down as they get setters:\n{}", problems.join("\n"));
}

#[test]
fn the_cable_text_guard_counts_assignments_and_borrows() {
    assert_eq!(field_text_writes("w.cable = x;\nif a.cable == b {}\nlet d = &mut e.cable;\nf.cable.clear();\nlet g = &h.cable;", ".cable", true), 3);
}

/// The ratchet of the core texts (`core_text.txt`, plan 2.29 PR 3): the core a connection runs on
/// is read from the core row of its cable that carries its key (`netlist::by_core_rows`); the
/// core of a wire is no longer a place to write it. `.core = …`, `&mut x.core` and
/// `x.core.clear()` are counted per file, the counts may only fall.
const CORE_TEXT_WRITES: &str = include_str!("core_text.txt");

#[test]
fn core_texts_are_not_written_beyond_the_list() {
    let found: BTreeMap<String, usize> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && !fills_its_own_model(p))
        .map(|p| (display(&p), field_text_writes(&std::fs::read_to_string(&p).unwrap(), ".core", true)))
        .filter(|(_, n)| *n > 0)
        .collect();
    let problems = ratchet_problems(&found, &listed_writes(CORE_TEXT_WRITES, "core_text.txt"));
    assert!(problems.is_empty(), "core text guard (openecraft/src/conventions/core_text.txt): put the connection on the core row of the cable (`assign_core`, `Cable::core_row_mut`), the wire fields count down:\n{}", problems.join("\n"));
}

/// The ratchet of the shields of the cables (`shield_text.txt`, plan 2.29 PR 3c): whether a cable is
/// shielded and where its shield is connected is the shield row that decides (`Cable::overall_shield`),
/// not a field of the cable. `.shielded = …`, `.shield_ends = …`, `&mut x.shielded` and `x.shielded.clear()`
/// are counted per file, the counts may only fall.
const SHIELD_TEXT_WRITES: &str = include_str!("shield_text.txt");

#[test]
fn cable_shields_are_not_written_beyond_the_list() {
    let found: BTreeMap<String, usize> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && !fills_its_own_model(p))
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            (display(&p), field_text_writes(&text, ".shielded", true) + field_text_writes(&text, ".shield_ends", true))
        })
        .filter(|(_, n)| *n > 0)
        .collect();
    let problems = ratchet_problems(&found, &listed_writes(SHIELD_TEXT_WRITES, "shield_text.txt"));
    assert!(problems.is_empty(), "shield guard (openecraft/src/conventions/shield_text.txt): set the shield of a cable on its shield row (`Cable::set_shielded`, `Cable::set_shield_ends`), the field writes count down:\n{}", problems.join("\n"));
}

#[test]
fn the_shield_guard_counts_writes_only() {
    assert_eq!(field_text_writes("c.shielded = Some(true);\nif c.shielded == x {}\nlet e = c.shield_ends();\nc.shield_ends = e;", ".shielded", true) + field_text_writes("c.shield_ends = e;\nlet e = c.shield_ends();", ".shield_ends", true), 2);
}

/// The ratchet of the device texts of the cabinet layouts (`layout_text.txt`, plan 2.2b PR 3): the
/// device and the owner of an enclosure (`device_tag`, `owner_device`) and the owner of a panel item
/// are derived from the name rows of their devices, set through `set_device_tag` and
/// `set_owner_device`; assignments and `clear()` are counted per file (the walks of `identity.rs`
/// and `tag_fields.rs` borrow them). The tag of a panel item is counted with the other tags
/// (`structure_text.txt`). What is left are the setters.
const LAYOUT_TEXT_WRITES: &str = include_str!("layout_text.txt");

#[test]
fn layout_device_texts_are_set_through_setters_and_the_rest_is_on_the_list() {
    let found: BTreeMap<String, usize> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p))
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            (display(&p), field_text_writes(&text, ".device_tag", false) + field_text_writes(&text, ".owner_device", false))
        })
        .filter(|(_, n)| *n > 0)
        .collect();
    let problems = ratchet_problems(&found, &listed_writes(LAYOUT_TEXT_WRITES, "layout_text.txt"));
    assert!(problems.is_empty(), "layout text guard (openecraft/src/conventions/layout_text.txt): set the device and owner of an enclosure or panel item with `set_device_tag` / `set_owner_device`:\n{}", problems.join("\n"));
}

#[test]
fn the_layout_text_guard_counts_writes_only() {
    assert_eq!(field_text_writes("e.device_tag = x;\nif a.device_tag == b {}\nlet d = &mut e.device_tag;\nf.device_tag.clear();", ".device_tag", false), 2);
}

#[test]
fn the_cable_text_guard_counts_tuple_assignments_and_every_change_of_the_string() {
    let writes = |text: &str| field_text_writes(text, ".cable", true);
    assert_eq!(writes("(w.cable, w.core) = Default::default();"), 1);
    assert_eq!(writes("(w.core, w.cable) = (a, b);"), 1);
    assert_eq!(writes("w.cable += \"x\";"), 1);
    assert_eq!(writes("w.cable.truncate(2);\nw.cable.retain(|c| c != ' ');\nw.cable.replace_range(..1, \"-\");\nw.cable.insert_str(0, \"=\");"), 4);
    // Reading in a tuple, a call or a comparison writes nothing.
    assert_eq!(writes("let t = (w.cable, w.core);\nf(w.cable, 1);\nif (a.cable, b) == c {}\nmatch (w.cable, x) {}"), 0);
}

/// The ratchet of the device texts of the harnesses and the cable accessories
/// (`harness_text.txt`, plan 2.2b PR 3): the device of a harness end (`End::device`) and the end
/// of a cable accessory (`Accessory::at`) are derived from the name rows of their devices, set
/// through `End::set_device` and `Accessory::set_at`; assignments, `&mut x.device` / `&mut x.at`
/// (an egui text field) and `clear()` are counted per file, in the files that reach the ends or the
/// accessories ([`reaches_harness_holders`]), as the names are common. The connectors and connection
/// points of a harness are `DeviceText`s, whose text is private.
const HARNESS_TEXT_WRITES: &str = include_str!("harness_text.txt");

/// Whether a source text reaches the ends of a harness or the accessories of a field cable:
/// `.ends`, `.accessories`, `harness::End` or `field::Accessory` as a whole name.
fn reaches_harness_holders(text: &str) -> bool {
    [".ends", ".accessories", "harness::End", "field::Accessory"]
        .iter()
        .any(|name| text.match_indices(name).any(|(i, _)| !text[i + name.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')))
}

#[test]
fn harness_device_texts_are_set_through_setters_and_the_rest_is_on_the_list() {
    let found: BTreeMap<String, usize> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && !fills_its_own_model(p))
        .filter_map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            reaches_harness_holders(&text).then(|| (display(&p), field_text_writes(&text, ".device", true) + field_text_writes(&text, ".at", true)))
        })
        .filter(|(_, n)| *n > 0)
        .collect();
    let problems = ratchet_problems(&found, &listed_writes(HARNESS_TEXT_WRITES, "harness_text.txt"));
    assert!(problems.is_empty(), "harness text guard (openecraft/src/conventions/harness_text.txt): set the device of a harness end or a cable accessory with `End::set_device` / `Accessory::set_at`:\n{}", problems.join("\n"));
}

#[test]
fn the_harness_text_guard_counts_writes_and_borrows() {
    assert_eq!(field_text_writes("e.at = x;\nif a.at == b {}\nlet d = &mut e.at;\nf.at.clear();\ng.device = y;", ".at", true), 3);
    assert_eq!(field_text_writes("e.device = x;\nif a.device == b {}\nlet d = &mut e.device;\nf.device.clear();\ng.device_ref = r;", ".device", true), 3);
}

/// The ratchet of the drawn fields of a page (`graphics_fields.txt`, plan 3.27 / 3.3, PR 7):
/// the document, shapes, dimensions, images and reference drawings are read and written through
/// `Page::graphics`, `graphics_mut`, `graphics_ready`, `graphics_if_loaded`, `has_graphics` and
/// `with_graphics`, so that they can stay on disk until a page is shown. Counted per file: every
/// `.document`, `.shapes`, `.dimensions`, `.images` and `.ref_drawings` that is not a method call
/// and whose holder is not one of [`OTHER_HOLDERS`], and the five names passed to a macro of the
/// same file (`take_list!(shapes, …)` would expand to `pg.shapes`). The readers moved crate by crate;
/// the last part made the fields private, so only the accessors themselves name them.
const GRAPHICS_FIELD_USES: &str = include_str!("graphics_fields.txt");

/// Names of the drawn fields of a page.
const GRAPHICS_FIELDS: [&str; 5] = ["document", "shapes", "dimensions", "images", "ref_drawings"];

/// Holders of fields of the same names that are no page (the last name before the field):
/// the clipboard (`clip`, `m.clip`, `t.content`, `c` of a macro), levels (`l`, `lv`, `level`),
/// model views (`m`, `model`, `view`), import results (`r`, `import`), the PDF writer and the
/// clipboard's own methods (`self`, `d`).
const OTHER_HOLDERS: [&str; 13] = ["c", "clip", "content", "d", "import", "l", "level", "lv", "m", "model", "r", "self", "view"];

/// A line without its comment and with its string literals emptied.
fn code_of(line: &str) -> String {
    let mut out = String::new();
    let (mut in_string, mut escaped) = (false, false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_string {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => {
                    in_string = false;
                    out.push('"');
                }
                _ => {}
            }
        } else if c == '\'' && (chars.clone().take(2).eq(['"', '\'']) || chars.clone().take(3).eq(['\\', '"', '\''])) {
            // A quote as a char literal (`'"'`, `'\"'`) opens no string.
            for c in chars.by_ref() {
                if c == '\'' {
                    break;
                }
            }
            out.push_str("''");
        } else if c == '"' {
            in_string = true;
            out.push('"');
        } else if c == '/' && chars.peek() == Some(&'/') {
            break;
        } else {
            out.push(c);
        }
    }
    out
}

/// The last name of the holder that ends at `end` of `code`: `pg` of `pg`, `pages` of
/// `prj.pages[i]`, `clip` of `m.clip`; empty when the line starts with the field.
fn holder_name(code: &str, end: usize) -> &str {
    let mut depth = 0;
    let mut start = end;
    for (i, c) in code[..end].char_indices().rev() {
        match c {
            ']' => depth += 1,
            '[' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            c if c.is_alphanumeric() || c == '_' => {}
            _ => break,
        }
        start = i;
    }
    let holder = &code[start..end];
    let last = holder.rsplit('.').next().unwrap_or_default();
    &last[..last.find('[').unwrap_or(last.len())]
}

/// Names of the macros a source text defines (`macro_rules! name`).
fn local_macros(text: &str) -> Vec<String> {
    text.split("macro_rules!").skip(1).filter_map(|rest| rest.split(|c: char| !(c.is_alphanumeric() || c == '_')).find(|w| !w.is_empty())).map(str::to_string).collect()
}

/// Direct uses of the drawn fields of a page in a source text (see [`GRAPHICS_FIELD_USES`]).
fn graphics_field_uses(text: &str) -> usize {
    let macros: Vec<String> = local_macros(text).into_iter().map(|m| format!("{m}!")).collect();
    let mut n = 0;
    let mut in_macro = 0usize;
    for line in text.lines() {
        let code = code_of(line);
        for field in GRAPHICS_FIELDS {
            let dotted = format!(".{field}");
            n += code
                .match_indices(&dotted)
                .filter(|(i, _)| {
                    let after = &code[i + dotted.len()..];
                    !after.starts_with(|c: char| c.is_alphanumeric() || c == '_') && !after.trim_start().starts_with('(') && !OTHER_HOLDERS.contains(&holder_name(&code, *i))
                })
                .count();
        }
        // The names passed to a macro of the file, from its call to its closing bracket.
        let mut rest = code.as_str();
        if in_macro == 0 {
            let Some(at) = macros.iter().filter_map(|m| code.find(m.as_str()).filter(|&i| !code[..i].ends_with("macro_rules! ")).map(|i| i + m.len())).min() else { continue };
            rest = &code[at..];
        }
        for c in rest.chars() {
            match c {
                '(' | '[' | '{' => in_macro += 1,
                ')' | ']' | '}' => in_macro = in_macro.saturating_sub(1),
                _ => {}
            }
        }
        n += rest
            .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
            .filter(|w| GRAPHICS_FIELDS.contains(w))
            .count();
    }
    n
}

/// What differs between the uses of the drawn fields found and `graphics_fields.txt`.
fn graphics_field_problems(found: &BTreeMap<String, usize>, listed: &BTreeMap<String, usize>) -> Vec<String> {
    let mut problems = Vec::new();
    for (path, &n) in found {
        match listed.get(path) {
            None => problems.push(format!("{path}: {n} direct use(s) of the drawn fields of a page, not on the list: use `graphics()`, `graphics_mut()` or `graphics_ready()` instead; a field of the same name of another type: add its holder to `OTHER_HOLDERS` or the file with its count to graphics_fields.txt")),
            Some(&l) if n > l => problems.push(format!("{path}: {n} direct uses, {l} listed: do not add direct uses of the drawn fields of a page; a field of the same name of another type: add its holder to `OTHER_HOLDERS` or raise the count in graphics_fields.txt")),
            Some(&l) if n < l => problems.push(format!("{path}: only {n} direct uses, {l} listed: lower the count in graphics_fields.txt to {n}")),
            _ => {}
        }
    }
    for (path, &l) in listed {
        if !found.contains_key(path) {
            problems.push(format!("{path}: no direct uses left, {l} listed: remove the line from graphics_fields.txt"));
        }
    }
    problems
}

#[test]
fn drawn_fields_of_pages_are_reached_through_the_accessors_and_the_rest_is_on_the_list() {
    let found: BTreeMap<String, usize> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && !fills_its_own_model(p))
        .map(|p| (display(&p), graphics_field_uses(&std::fs::read_to_string(&p).unwrap())))
        .filter(|(_, n)| *n > 0)
        .collect();
    let problems = graphics_field_problems(&found, &listed_writes(GRAPHICS_FIELD_USES, "graphics_fields.txt"));
    assert!(problems.is_empty(), "drawn fields guard (openecraft/src/conventions/graphics_fields.txt):\n{}", problems.join("\n"));
}

#[test]
fn the_drawn_fields_guard_fails_a_new_direct_use_and_a_stale_count() {
    let text = "for s in &pg.shapes {}\npg.images.push(i);\nlet d = page.document.as_ref();\n// pg.shapes.clear();\nlet g = pg.graphics().shapes();\nx.documents.len();\nlet n = r.shapes_len;\npg.graphics_mut().images_mut().push(i);\nlet r = &mut pg.ref_drawings;\nprj.pages[i].dimensions.clear();";
    assert_eq!(graphics_field_uses(text), 5, "fields count, accessors and other names do not");
    let listed = listed_writes("a.rs 1", "graphics_fields.txt");
    let more = BTreeMap::from([("a.rs".to_string(), graphics_field_uses("pg.shapes.len();\npg.images.len();"))]);
    assert!(graphics_field_problems(&more, &listed)[0].contains("2 direct uses, 1 listed"));
    let new = BTreeMap::from([("b.rs".to_string(), graphics_field_uses("let n = page.dimensions.len();"))]);
    let problem = &graphics_field_problems(&new, &BTreeMap::new())[0];
    assert!(problem.contains("not on the list") && problem.contains("another type"), "{problem}");
    let fewer = BTreeMap::from([("a.rs".to_string(), 1)]);
    assert!(graphics_field_problems(&fewer, &listed_writes("a.rs 2", "graphics_fields.txt"))[0].contains("lower the count"));
    assert_eq!(graphics_field_uses("pg.graphics().shapes().len();"), 0);
    assert!(graphics_field_problems(&BTreeMap::new(), &listed)[0].contains("no direct uses left"));
    assert!(graphics_field_problems(&BTreeMap::from([("a.rs".to_string(), 1)]), &listed).is_empty());
}

#[test]
fn the_drawn_fields_guard_skips_comments_strings_and_other_holders() {
    assert_eq!(graphics_field_uses("let n = pg.graphics().shapes().len(); // was pg.shapes.len()"), 0);
    assert_eq!(graphics_field_uses("r(\"page.document\", \"x // y\"); let u = \"http://a.images\";"), 0);
    assert_eq!(graphics_field_uses("let s = \"a\\\" .shapes\"; pg.images.len();"), 1, "an escaped quote stays in the string");
    assert_eq!(graphics_field_uses("if c == '\"' || c == '\\\"' { pg.shapes.clear(); }"), 1, "a quote as a char literal opens no string");
    let others = "for s in &clip.shapes {}\nm.clip.shapes = v;\nt.content.shapes.len();\nlevel.ref_drawings.push(r);\nlv.ref_drawings.iter();\nm.dimensions.clear();\nself.images.push(i);\nr.shapes";
    assert_eq!(graphics_field_uses(others), 0);
    assert_eq!(graphics_field_uses("prj.pages[page_i].shapes.push(s);\nold.shapes.iter();\n    .shapes\n"), 3);
    let nested = "x(&prj.pages[a[0]].shapes";
    assert_eq!(holder_name(nested, nested.find(".shapes").unwrap()), "pages");
}

#[test]
fn the_drawn_fields_guard_counts_the_names_passed_to_a_macro_of_the_file() {
    let renumber = "macro_rules! renumber {\n    ($($list:ident),*) => { $(for x in &mut pg.$list {})* };\n}\nrenumber!(symbols, wires, shapes, dimensions, images, conn_defs);";
    assert_eq!(graphics_field_uses(renumber), 3);
    let table = "macro_rules! page_objects { () => {} }\npage_objects!(\n    Symbol(SymbolInst) => symbols,\n    Shape(Shape) => shapes,\n    RefDrawing(RefDrawing) => ref_drawings,\n);\nlet shapes = 1;";
    assert_eq!(graphics_field_uses(table), 2, "inside the call only");
    // Macros of other files (`vec!`, `json!`, `format!`) are not followed.
    assert_eq!(graphics_field_uses("let v = vec![shapes, images];\nformat!(\"{}\", document);"), 0);
}

#[test]
fn the_harness_text_guard_reads_the_files_that_reach_ends_or_accessories() {
    assert!(reaches_harness_holders("for e in &mut h.ends {"));
    assert!(reaches_harness_holders("prj.field.accessories.push(a);"));
    assert!(reaches_harness_holders("fn f(e: &mut crate::model::harness::End) {}"));
    assert!(!reaches_harness_holders("if s.ends_with(':') { gesture.at = p; }"));
    assert!(!reaches_harness_holders("use openecraft_parts::field::AccessoryKind;"));
}

/// Every built-in check and report declares what it reads (roadmap 2.4), so an edit of something else keeps its
/// result: a new one that is a plain function of the whole project fails here. Declare its reads with
/// `Report::reads` and its `areas`, `Check::reading` or `Registry::check_reads` with their areas, or `Check::declared`.
#[test]
fn no_built_in_check_or_report_reads_everything() {
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let checks = plugins.checks().filter(|c| matches!(c.reads, openecraft_api::Reads::Everything)).map(|c| format!("check {}", c.name));
    let reports = plugins.reports().filter(|r| r.reads.is_none()).map(|r| format!("report {}", r.name));
    let found: Vec<String> = checks.chain(reports).collect();
    assert!(plugins.checks().next().is_some() && plugins.reports().next().is_some());
    assert!(found.is_empty(), "declare what these read, they would run again after every edit:\n{}", found.join("\n"));
}

/// The built-in checks and reports are registries of `openecraft-analysis`
/// (`docs/roadmap`, 2.45): the non-test code of core takes the reports and the analysis
/// it draws from its caller and names none of them.
#[test]
fn core_code_does_not_call_the_builtin_checks_and_reports() {
    const NAMES: [&str; 5] = ["with_builtin", "checks::builtin", "reports::builtin", "run_builtin", "Analysis::checked"];
    let src = core_src();
    let mut found = Vec::new();
    for file in rust_files(&src) {
        let rel = file.strip_prefix(&src).unwrap();
        let name = file.file_name().unwrap().to_string_lossy().to_string();
        if name == "tests.rs" || name == "testkit.rs" || rel.components().any(|c| c.as_os_str() == "tests") {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim_start().starts_with("//")) {
            if let Some(name) = NAMES.iter().find(|name| line.contains(**name)) {
                found.push(format!("{}:{}: {name}", rel.display(), n + 1));
            }
        }
    }
    assert!(found.is_empty(), "core code must take the checks and reports from its caller:
{}", found.join("
"));
}

/// The functions of `App` that hand the panes what they read and do what they ask (roadmap 2.46). They need the whole
/// `App`: the answers of the panes are the work of the window. Everything else a pane draws is a function that takes
/// the `Session` and the pane's own state, in `openecraft-panes`.
const PANE_DISPATCHERS: [(&str, &str); 4] = [
    ("openecraft/src/app/dock_ui.rs", "page_pane"),
    ("openecraft/src/app/dock_ui.rs", "pane_content"),
    ("openecraft/src/app/dock_ui.rs", "tool_pane"),
    ("openecraft/src/app/navigator.rs", "navigator"),
];

/// Rows of buttons that run commands of the window, drawn by a dispatcher beside its pane.
const COMMAND_ROWS: [&str; 3] = ["page_context_menu", "pages_toolbar", "simulation_toolbar"];

/// The words of a piece of source text.
fn code_words(code: &str) -> impl Iterator<Item = &str> {
    code.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty())
}

/// The panes on `App` in the source files `(path, text)`, each with its file: a function with the `App` and a `Ui`
/// among its parameters under any name, a method with a `Ui` named like a pane that is no dispatcher, and in a
/// dispatcher a method that takes a `Ui` and is neither a dispatcher nor a row of commands, the whole `App` handed on
/// and what it draws itself (`pane_content` alone draws the frame of a pane). Whatever the order of the parameters, the
/// line breaks and the spelling of `egui::Ui`.
fn panes_on_app(files: &[(String, String)]) -> Vec<(String, String)> {
    // Every function: its file, name, parameters (with what stands before the body) and body.
    let mut functions: Vec<(&str, String, String, String)> = Vec::new();
    for (path, text) in files {
        let code: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join(" ");
        let code = code.split_whitespace().collect::<Vec<_>>().join(" ").replace("( ", "(").replace(" .", ".");
        for rest in code.split("fn ").skip(1) {
            let (head, body) = rest.split_once('{').unwrap_or((rest, ""));
            let name = code_words(head).next().unwrap_or("");
            functions.push((path, name.to_string(), head[head.find(name).unwrap_or(0) + name.len()..].to_string(), body.to_string()));
        }
    }
    let has = |params: &str, word: &str| code_words(params).any(|w| w == word);
    let drawing: Vec<&str> = functions.iter().filter(|(_, _, params, _)| has(params, "self") && has(params, "Ui")).map(|(_, name, ..)| name.as_str()).collect();
    let mut found = Vec::new();
    for (path, name, params, body) in &functions {
        let mut add = |what: String| found.push((path.to_string(), what));
        let name = name.as_str();
        if !PANE_DISPATCHERS.contains(&(*path, name)) || !has(params, "self") {
            let pane = name.ends_with("_pane") || name == "navigator" || name == "start_page";
            if has(params, "Ui") && (has(params, "App") || has(params, "self") && pane) {
                add(name.to_string());
            }
            continue;
        }
        let word_at = |at: usize| !body[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        for (at, _) in body.match_indices("self").filter(|(at, _)| word_at(*at)) {
            let after = &body[at + "self".len()..];
            if let Some(member) = after.strip_prefix('.') {
                let method = code_words(member).next().unwrap_or("");
                let known = COMMAND_ROWS.contains(&method) || PANE_DISPATCHERS.iter().any(|(_, d)| *d == method);
                if member[method.len()..].starts_with('(') && drawing.contains(&method) && !known {
                    add(method.to_string());
                }
            } else if !after.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                add(format!("{name}, which hands on the whole App"));
            }
        }
        if name != "pane_content" && body.match_indices("ui.").any(|(at, _)| word_at(at) && !body[at..].starts_with("ui.ctx()")) {
            add(format!("{name}, which draws by itself"));
        }
    }
    found
}

#[test]
fn no_pane_takes_the_app() {
    let files: Vec<(String, String)> = all_rust_files().into_iter().filter(|p| !is_test_file(p) && display(p).starts_with("openecraft/src/")).map(|p| (display(&p), std::fs::read_to_string(&p).unwrap())).collect();
    for (path, name) in PANE_DISPATCHERS {
        assert!(files.iter().any(|(p, text)| p == path && text.contains(&format!("fn {name}(&mut self"))), "{path}: {name} is gone: take it off PANE_DISPATCHERS");
    }
    let found: Vec<String> = panes_on_app(&files).into_iter().map(|(path, name)| format!("{path}: {name}")).collect();
    assert!(found.is_empty(), "a pane takes the `Session` and its own state, not `&mut App`; what it needs done by the window it returns:\n{}", found.join("\n"));
}

#[test]
fn a_pane_on_the_app_is_found() {
    let names = |files: &[(&str, &str)]| -> Vec<String> {
        let files: Vec<(String, String)> = files.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect();
        panes_on_app(&files).into_iter().map(|(_, name)| name).collect()
    };
    let text = "impl App {
    pub(super) fn a_pane(&mut self, ui: &mut egui::Ui) {}
    // fn b_pane(&mut self, ui: &mut egui::Ui)
    fn navigator(
        &mut self,
        ui: &mut Ui,
        idx: &Index) {}
    fn navigator_header(&mut self, ui: &mut egui::Ui) {}
    fn d_pane(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {}
}
pub(super) fn c_pane(session: &mut Session, ui: &mut egui::Ui) {}
pub(super) fn notes(app: &mut App, ui: &mut egui::Ui) {}
fn page_pane<'a>(ui: &mut Ui, app: &'a mut super::App) {}
fn asked(app: &mut App, ctx: &egui::Context) {}";
    assert_eq!(names(&[("openecraft/src/app/a.rs", text)]), ["a_pane", "navigator", "d_pane", "notes", "page_pane"]);
    let methods = "impl App {
    fn reports(&mut self, ui: &mut egui::Ui) {}
    fn notes(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {}
    fn asked(&mut self, ctx: &egui::Context, out: Out) {}
    fn simulation_toolbar(&mut self, ui: &mut egui::Ui) {}
}";
    let dock = |body: &str| names(&[("openecraft/src/app/a.rs", methods), ("openecraft/src/app/dock_ui.rs", &format!("fn tool_pane(&mut self, ui: &mut egui::Ui, t: ToolPane) {{ {body} }}"))]);
    assert!(dock("self.simulation_toolbar(ui); let out = help_pane(&self.parts_ui.server, ui); self.asked(ui.ctx(), out);").is_empty());
    assert_eq!(dock("self.reports(ui);"), ["reports"]);
    assert_eq!(dock("self.notes(&ctx, ui);"), ["notes"]);
    assert_eq!(dock("frame.show(ui, |inner| self.reports(inner));"), ["reports"]);
    assert_eq!(dock("super::notes_ui::notes_pane(self, ui);"), ["tool_pane, which hands on the whole App"]);
    assert_eq!(dock("ui.label(tr(\"Reports\"));"), ["tool_pane, which draws by itself"]);
}

/// The servers a web editor starts with are set like the legal notice: in config.js
/// beside the page, by the Docker images and in the documentation.
#[test]
fn the_servers_of_a_web_editor_are_set_the_same_way_everywhere() {
    let read = |path: &str| std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}")).replace("\r\n", "\n");
    let writer = read("installer/docker/website-config.sh");
    let dockerfile = read("installer/docker/Dockerfile");
    let editor_image = dockerfile.split("AS editor-web").nth(1).and_then(|rest| rest.split("\nFROM ").next()).expect("the image of the web editor");
    let compose = read("installer/docker/compose.yaml");
    let docs = read("docs/installation.md");
    for (name, variable) in [("partsServer", "OPENECRAFT_PARTS_SERVER_URL"), ("projectServer", "OPENECRAFT_PROJECT_SERVER_URL")] {
        for config in ["openecraft/config.js", "website/config.js"] {
            let text = read(config);
            assert!(text.contains(&format!("\n    {name}: \"")) && text.contains(variable), "{config}: {name}");
        }
        assert!(writer.contains(&format!("setting(\"    \", \"{name}\", \"{variable}\")")), "website-config.sh: {name}");
        assert!(editor_image.contains(&format!("{variable}=")), "Dockerfile, editor-web: {variable}");
        assert!(compose.contains(&format!("{variable}: ${{{variable}:-}}")), "compose.yaml: {variable}");
        assert!(docs.contains(name) && docs.contains(variable), "docs/installation.md: {name}");
    }
}

/// JSON files are the one project store (ADR 0015, roadmap 3.24): no member keeps a
/// project in SQLite; only the parts server has a SQLite storage of its own.
#[test]
fn the_workspace_has_no_sqlite_project_store() {
    for src in source_dirs() {
        let krate = src.parent().unwrap();
        let manifest = std::fs::read_to_string(krate.join("Cargo.toml")).unwrap();
        assert!(!manifest.contains("openecraft-store-sqlite"), "{}", krate.display());
        if krate.ends_with("parts-server") {
            continue;
        }
        assert!(!manifest.lines().any(sqlite_dependency), "{} depends on SQLite", krate.display());
    }
}

/// The version of a dependency several crates take is in `[workspace.dependencies]` of the root manifest only:
/// a crate names it with `{ workspace = true }`.
#[test]
fn shared_dependencies_have_their_version_once() {
    let manifest = std::fs::read_to_string(root().join("Cargo.toml")).unwrap();
    let shared: Vec<&str> = manifest.split("[workspace.dependencies]").nth(1).unwrap().lines().take_while(|l| !l.starts_with('[')).filter_map(|l| l.split_once(" = ").map(|(name, _)| name)).collect();
    assert!(shared.len() > 30, "{shared:?}");
    // The JavaScript engine of code mode takes an older `getrandom`.
    let other_version = [("crates/openecraft-codemode/Cargo.toml", "getrandom")];
    let mut problems = Vec::new();
    for src in source_dirs() {
        let path = src.parent().unwrap().join("Cargo.toml");
        for line in std::fs::read_to_string(&path).unwrap().lines() {
            let Some((name, value)) = line.split_once(" = ") else { continue };
            if shared.contains(&name) && !value.contains("workspace = true") && !other_version.contains(&(display(&path).as_str(), name)) {
                problems.push(format!("{}: {line}", display(&path)));
            }
        }
    }
    assert!(problems.is_empty(), "take the version from the workspace:\n{}", problems.join("\n"));
}

/// A manifest line outside comments that names `rusqlite` or `libsqlite3-sys`.
fn sqlite_dependency(line: &str) -> bool {
    let code = line.split('#').next().unwrap_or_default();
    code.contains("rusqlite") || code.contains("libsqlite3-sys")
}

#[test]
fn sqlite_dependencies_are_found_in_every_manifest_form() {
    for line in ["rusqlite = \"0.32\"", "  rusqlite = { version = \"0.32\" }", "[dependencies.rusqlite]", "[target.'cfg(unix)'.dependencies.rusqlite]", "db = { package = \"rusqlite\", version = \"0.32\" }", "libsqlite3-sys = \"0.30\""] {
        assert!(sqlite_dependency(line), "{line}");
    }
    for line in ["# rusqlite was removed", "serde = \"1\"", "name = \"x\" # no rusqlite here"] {
        assert!(!sqlite_dependency(line), "{line}");
    }
}

#[test]
fn a_ratchet_list_names_its_file_and_takes_a_tab() {
    assert_eq!(listed_writes("a.rs\t3", "graphics_fields.txt")["a.rs"], 3);
    let panic = std::panic::catch_unwind(|| listed_writes("crates/x/src/a.rs", "graphics_fields.txt")).unwrap_err();
    let message = panic.downcast_ref::<String>().unwrap();
    assert!(message.starts_with("graphics_fields.txt: "), "{message}");
}

/// The ratchet of the function data read and written at a symbol (`function_fields.txt`, roadmap 2.19): a further placement
/// keeps none, so a reader goes through `Project::function_of` and a writer through `editable_function`. Counted per file:
/// `.function_text` and `.function_def` of any holder, `.values` of the holders [`SYMBOL_HOLDERS`].
const FUNCTION_FIELD_USES: &str = include_str!("function_fields.txt");

/// Names symbols usually go by (the last name before the field).
const SYMBOL_HOLDERS: [&str; 6] = ["s", "sym", "symbol", "inst", "edited", "symbols"];

/// The uses in a source text; `function_of(s).function_text` is read at the function and not counted.
fn function_field_uses(text: &str) -> usize {
    let uses = |code: &str, field: &str, holders: Option<&[&str]>| {
        code.match_indices(field)
            .filter(|(i, _)| !code[i + field.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '('))
            .filter(|(i, _)| !code[..*i].ends_with(')') && holders.is_none_or(|h| h.contains(&holder_name(code, *i))))
            .count()
    };
    text.lines().map(code_of).map(|code| uses(&code, ".function_text", None) + uses(&code, ".function_def", None) + uses(&code, ".values", Some(&SYMBOL_HOLDERS))).sum()
}

fn function_field_problems(found: &BTreeMap<String, usize>, listed: &BTreeMap<String, usize>) -> Vec<String> {
    let mut problems = Vec::new();
    for path in found.keys().chain(listed.keys()).collect::<BTreeSet<_>>() {
        let (n, l) = (found.get(path).copied().unwrap_or(0), listed.get(path).copied().unwrap_or(0));
        if n > l {
            problems.push(format!("{path}: {n} uses of function data at a symbol, {l} listed: a further placement holds none, so read through `Project::function_of(s)` and write to `Project::editable_function(id)`; a field of the same name of another type: raise the count in function_fields.txt"));
        } else if n < l {
            problems.push(format!("{path}: only {n} uses of function data at a symbol, {l} listed: lower the count in function_fields.txt (no line for 0)"));
        }
    }
    problems
}

#[test]
fn function_data_is_read_at_the_function_and_the_rest_is_on_the_list() {
    let found: BTreeMap<String, usize> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && !fills_its_own_model(p))
        .map(|p| (display(&p), function_field_uses(&std::fs::read_to_string(&p).unwrap())))
        .filter(|(_, n)| *n > 0)
        .collect();
    let problems = function_field_problems(&found, &listed_writes(FUNCTION_FIELD_USES, "function_fields.txt"));
    assert!(problems.is_empty(), "function data guard (openecraft/src/conventions/function_fields.txt):\n{}", problems.join("\n"));
}

#[test]
fn the_function_data_guard_counts_symbols_and_skips_resolved_ones() {
    let text = "let t = &s.function_text;\nprj.pages[i].symbols[k].values.get(key);\nrow.function_def.clear();\n// s.function_text\nlet a = prj.function_of(s).function_text.clone();\ndevice.values.len();\ns.function_texts();";
    assert_eq!(function_field_uses(text), 3);
    let count = |n| BTreeMap::from([("a.rs".to_string(), n)]);
    assert!(function_field_problems(&count(2), &count(2)).is_empty());
    assert!(function_field_problems(&count(3), &count(2))[0].contains("3 uses"));
    assert!(function_field_problems(&BTreeMap::new(), &count(2))[0].contains("lower the count"));
}

/// The symbol of a further placement is no function: whether one is an overview is asked of the placed symbol.
#[test]
fn overviews_are_asked_of_the_placed_symbol() {
    let raw = |line: &str| line.contains("Func::Overview") && ["def.func", "d.func"].iter().any(|f| line.match_indices(f).any(|(i, _)| !line[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_')));
    let problems: Vec<String> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p))
        .flat_map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            text.lines().enumerate().filter(|(_, l)| raw(&code_of(l)) && !l.contains(".func(&")).map(|(i, _)| format!("{}:{}", display(&p), i + 1)).collect::<Vec<_>>()
        })
        .collect();
    assert!(problems.is_empty(), "use `s.func(&def)` instead of `def.func` to find overviews:\n{}", problems.join("\n"));
}

/// Roadmap 2.21 decision 5: the order of a strip or a plug and the blocks of a strip are on its
/// terminals and pins (`SymbolInst::sort_key`, `level`, `block`). `StripData::order`,
/// `StripData::levels` and `PlugData::order` of older files and clips are read where they are
/// upgraded alone: a line that names a strip or plug and reads `.order` or `.levels`, or builds
/// the row with `order:` or `levels:`.
#[test]
fn the_order_of_strips_and_plugs_is_read_by_the_upgrade_alone() {
    const UPGRADE: [&str; 6] = [
        // the strips as the file has them, brought to the present form with the project
        "crates/openecraft-import/src/output/records.rs",
        "crates/openecraft-model/src/model.rs",
        "crates/openecraft-model/src/model/ops.rs",
        "crates/openecraft-model/src/model/terminal_order.rs",
        "crates/openecraft-model/src/model/terminal_blocks.rs",
        "crates/openecraft-design/src/macros.rs",
    ];
    let problems: Vec<String> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && !fills_its_own_model(p) && !UPGRADE.contains(&display(p).as_str()))
        .flat_map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            text.lines().enumerate().filter(|(_, l)| reads_strip_order(&code_of(l))).map(|(i, _)| format!("{}:{}", display(&p), i + 1)).collect::<Vec<_>>()
        })
        .collect();
    assert!(problems.is_empty(), "the order of a strip or plug and the blocks of a strip are on its symbols: use `strips::terminals`, `move_before`, `set_order`, `set_level` or `plugs::pins`, `move_pin`:\n{}", problems.join("\n"));
}

/// Whether a line of code reads the order of a strip or plug row or the levels of a strip row
/// ([`the_order_of_strips_and_plugs_is_read_by_the_upgrade_alone`]).
fn reads_strip_order(code: &str) -> bool {
    let field = |name: &str| code.match_indices(name).any(|(i, _)| !code[i + name.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_'));
    let names = |rows: &[&str]| rows.iter().any(|t| code.contains(t));
    (field(".order") && names(&["strips", "plugs", "StripData", "PlugData"]))
        || (field(".levels") && names(&["strips", "StripData"]))
        || (code.contains("order:") && names(&["StripData {", "PlugData {"]))
        || (field("levels") && names(&["StripData {"]))
}

/// Roadmap 2.21 decision 5, PR 4: the jumpers of a strip are links between its terminals
/// (`StripData::links`). `StripData::jumpers` and `StripData::jumper_kinds` of older files and clips
/// are read where they are upgraded alone.
#[test]
fn the_jumpers_by_number_are_read_by_the_upgrade_alone() {
    const UPGRADE: [&str; 4] = ["crates/openecraft-import/src/output/records.rs", "crates/openecraft-model/src/model/jumper_links.rs", "crates/openecraft-model/src/model/terminal_blocks.rs", "crates/openecraft-design/src/macros.rs"];
    let problems: Vec<String> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && !fills_its_own_model(p) && !UPGRADE.contains(&display(p).as_str()))
        .flat_map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            text.lines().enumerate().filter(|(_, l)| reads_jumper_numbers(&code_of(l))).map(|(i, _)| format!("{}:{}", display(&p), i + 1)).collect::<Vec<_>>()
        })
        .collect();
    assert!(problems.is_empty(), "the jumpers of a strip are links: use `strips::chains`, `jumper_numbers`, `set_jumper` or `set_jumper_kind`:\n{}", problems.join("\n"));
}

/// Whether a line of code reads the jumpers by number of a strip row ([`the_jumpers_by_number_are_read_by_the_upgrade_alone`]).
fn reads_jumper_numbers(code: &str) -> bool {
    [".jumpers", ".jumper_kinds"].iter().any(|f| code.match_indices(f).any(|(i, _)| !code[i + f.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')))
}

#[test]
fn the_jumper_guard_finds_the_fields_alone() {
    assert!(reads_jumper_numbers("for (k, n) in &data.jumpers {"));
    assert!(reads_jumper_numbers("data.jumper_kinds.get(&n)"));
    assert!(!reads_jumper_numbers("let jumpers = strips::strip_jumpers(prj, strip);"));
    assert!(!reads_jumper_numbers("jumpers.iter().map(|j| j.number)"));
}

#[test]
fn the_strip_order_guard_finds_reads_and_rows_only() {
    assert!(reads_strip_order("let o = &prj.strips[t].order;"));
    assert!(reads_strip_order("plugs.insert(t, PlugData { order: v });"));
    assert!(!reads_strip_order("let order: Vec<String> = crate::plugs::designations(prj, plug);"));
    assert!(!reads_strip_order("prj.strips.get(t).map(|d| d.order_number)"));
    assert!(reads_strip_order("prj.strips.entry(t).or_default().levels.insert(l, 2);"));
    assert!(reads_strip_order("strips.insert(t, StripData { levels, ..d });"));
    assert!(!reads_strip_order("let top = e.levels.iter().max();"));
    assert!(!reads_strip_order("bld::level_index(b, key).map(|li| b.levels[li].id)"));
}

/// Roadmap 2.23 (D-AG05): what a switched-off option holds stays on its page, apart from what is in effect
/// (`options::settle`). The lists of a page hold what is in effect; the rest is read by the files below alone, so the
/// netlist, checks, reports and exports cannot take it for part of the project.
#[test]
fn switched_off_content_is_read_by_the_listed_files_alone() {
    const READERS: &[(&str, &str)] = &[
        ("crates/openecraft-api/src/builtin/devices.rs", "a device of a switched-off symbol is not left over"),
        ("crates/openecraft-api/src/builtin/management.rs", "the commands of the options"),
        ("crates/openecraft-api/src/builtin/pages.rs", "pages of a removed page type"),
        ("crates/openecraft-api/src/builtin/standards.rs", "the arrangement a switched-off symbol names is in use"),
        ("crates/openecraft-api/src/builtin/tables.rs", "the command find, when it is asked for"),
        ("crates/openecraft-api/src/external.rs", "the report block a plugin names on a page"),
        ("crates/openecraft-canvas/src/editor.rs", "the page shown draws it faint"),
        ("crates/openecraft-core/src/collab.rs", "the locks and the merge of a page cover all it holds"),
        ("crates/openecraft-core/src/collab/section_rights.rs", "the rights on a page cover all it holds"),
        ("crates/openecraft-core/src/compare.rs", "a page taken over keeps its switched-off content"),
        ("crates/openecraft-core/src/config/instances.rs", "a generated page that is switched off is not generated again"),
        ("crates/openecraft-core/src/config/instances/convert.rs", "a generated page that is switched off goes over to the configuration too"),
        ("crates/openecraft-core/src/config/instances/decide.rs", "a generated page that is switched off can become the user's"),
        ("crates/openecraft-core/src/config/instances/follow.rs", "a page named to be replaced that is switched off is told with the reason"),
        ("crates/openecraft-core/src/cross_select.rs", "the data of a device with a switched-off function stays"),
        ("crates/openecraft-core/src/forms.rs", "a form in use on a switched-off page is in use"),
        ("crates/openecraft-core/src/merge_check/values.rs", "the tags and numbers a merge brought onto switched-off content"),
        ("crates/openecraft-core/src/project_copy.rs", "a copy without pages has no switched-off ones"),
        ("crates/openecraft-core/src/render/switched_off.rs", "the faint drawing, for the editor alone"),
        ("crates/openecraft-core/src/report_blocks.rs", "the pages of a renamed report block"),
        ("crates/openecraft-core/src/revision.rs", "a release covers what is switched off"),
        ("crates/openecraft-core/src/search.rs", "the search finds it when it is asked for"),
        ("crates/openecraft-core/src/storage.rs", "the files of a project"),
        ("crates/openecraft-core/src/subproject.rs", "a subproject takes it along"),
        ("crates/openecraft-core/src/transfer.rs", "a copied page takes it along"),
        ("crates/openecraft-core/src/transfer/adapt.rs", "the data of a device with a switched-off function stays when its page is replaced"),
        ("crates/openecraft-core/src/unplaced.rs", "a device of a switched-off symbol is not to be placed"),
        ("crates/openecraft-core/src/verify.rs", "the integrity of all data"),
        ("crates/openecraft-design/src/conndef.rs", "an end that is switched off is no orphan"),
        ("crates/openecraft-design/src/interchange.rs", "ids in use"),
        ("crates/openecraft-design/src/line.rs", "a wire switched off keeps the core of its freed row"),
        ("crates/openecraft-design/src/macro_boxes.rs", "a symbol of a macro that is switched off is not missing"),
        ("crates/openecraft-design/src/macro_boxes/by_hand.rs", "a page with switched-off items of the user is not deleted"),
        ("crates/openecraft-design/src/macro_boxes/change.rs", "a macro with switched-off items is not changed"),
        ("crates/openecraft-design/src/ops.rs", "names and references follow a rename"),
        ("crates/openecraft-design/src/strips.rs", "a jumper to a terminal that is switched off is no loose end"),
        ("crates/openecraft-design/src/symbol_inputs.rs", "the values of placed symbols follow a renamed input"),
        ("crates/openecraft-model/src/changes.rs", "what an edit touched"),
        ("crates/openecraft-model/src/functions.rs", "the symbols of a removed function definition"),
        ("crates/openecraft-model/src/graphics.rs", "layers and line types follow a rename"),
        ("crates/openecraft-model/src/id_use.rs", "ids in use, counted per page"),
        ("crates/openecraft-model/src/release_guard.rs", "a release covers what is switched off"),
        ("crates/openecraft-model/src/identity.rs", "ids in use"),
        ("crates/openecraft-model/src/maintenance.rs", "what only switched-off content uses is in use"),
        ("crates/openecraft-model/src/model.rs", "the field of a page"),
        ("crates/openecraft-model/src/model/config.rs", "the key of a rule is not given again while a switched-off page has it"),
        ("crates/openecraft-model/src/model/jumper_links.rs", "the upgrade of older files"),
        ("crates/openecraft-model/src/model/line.rs", "a shield point that is switched off follows its shield into the copy of a cable"),
        ("crates/openecraft-model/src/model/macro_box.rs", "the box of a generated page is switched off with its items"),
        ("crates/openecraft-model/src/model/options.rs", "the lists themselves"),
        ("crates/openecraft-model/src/model/page_graphics.rs", "the drawings of all pages"),
        ("crates/openecraft-core/src/tables.rs", "a device that is switched off is not unplaced"),
        ("crates/openecraft-model/src/model/potentials.rs", "connection classes follow a rename"),
        ("crates/openecraft-model/src/model/region.rs", "the identifiers of all structure boxes"),
        ("crates/openecraft-model/src/model/report_blocks.rs", "the pages of a report block"),
        ("crates/openecraft-model/src/model/structure_levels.rs", "the levels of all identifiers"),
        ("crates/openecraft-model/src/model/structure_refs.rs", "the rows of all identifiers"),
        ("crates/openecraft-model/src/options.rs", "the filter"),
        ("crates/openecraft-model/src/placements.rs", "a function that is switched off is not gone"),
        ("crates/openecraft-model/src/properties.rs", "the property values of all symbols"),
        ("crates/openecraft-model/src/props.rs", "the property arrangement of all symbols"),
        ("crates/openecraft-model/src/props/settle.rs", "the arrangement a switched-off symbol names, at the merge of a branch"),
        ("crates/openecraft-model/src/schema.rs", "a renamed property of all symbols"),
        ("crates/openecraft-model/src/sections.rs", "page names follow the number of their section"),
        ("crates/openecraft-model/src/structure.rs", "page codes follow a rename, those in use stay"),
        ("crates/openecraft-model/src/structure/segments.rs", "the identifiers in use"),
        ("crates/openecraft-model/src/structure/tag_fields.rs", "the tags of all symbols"),
        ("crates/openecraft-model/src/symlib.rs", "a symbol in use on switched-off content is in use"),
        ("crates/openecraft-model/src/symlib/dxf_keys.rs", "the upgrade of older files"),
        ("crates/openecraft-model/src/text_sizes.rs", "the upgrade of older files"),
        ("crates/openecraft-model/src/translation.rs", "the texts in use"),
        ("crates/openecraft-model/src/working_copy.rs", "new ids for all objects"),
        ("crates/openecraft-panes/src/app/switched_off_ui.rs", "the faint pages of the page list and their window"),
        ("openecraft/src/app/switched_off_ui.rs", "the option of a faint item or page"),
    ];
    let reads = |text: &str| text.lines().any(|l| reads_switched_off(&code_of(l)));
    let problems: Vec<String> = all_rust_files()
        .into_iter()
        .filter(|p| !is_test_file(p) && !READERS.iter().any(|(name, _)| *name == display(p)))
        .filter(|p| reads(&std::fs::read_to_string(p).unwrap()))
        .map(|p| display(&p))
        .collect();
    assert!(problems.is_empty(), "read `pages` and the lists of a page, they hold what is in effect; a file that has to know switched-off content is listed here with its reason:\n{}", problems.join("\n"));
    assert_pins_in_use(&READERS.iter().map(|(name, _)| *name).collect::<Vec<_>>(), reads);
}

/// Whether a line of code reaches switched-off content ([`switched_off_content_is_read_by_the_listed_files_alone`]).
fn reads_switched_off(code: &str) -> bool {
    const NAMES: [&str; 34] = [
        ".switched_off",
        "switched_off_items",
        "take_switched_off_items",
        "fit_switched_off",
        "leave_switched_off_out",
        "switched_off_pages",
        "switched_off_pages_mut",
        "switched_off_ids",
        "switched_off_in",
        "each_switched_off_mut",
        "each_symbol_mut",
        "switched_off_members",
        "carry_switched_off",
        "drop_switched_off_pages",
        "holds_switched_off",
        "SwitchedOff::of",
        "switched_off_alone",
        "switched_off_by",
        "switched_off_page_alone",
        "switched_off_places",
        "switched_off_apart",
        "find_switched_off",
        "switch_all_on",
        "switch_all_options_on",
        "with_all_options",
        "option_content",
        "whole_pages",
        "whole_pages_mut",
        "whole_pages_mut_if",
        "whole_project",
        "lost_content",
        "lost_structures",
        "held_structures",
        "held_structures_mut",
    ];
    let word = |c: char| c.is_alphanumeric() || c == '_';
    NAMES.iter().any(|name| code.match_indices(name).any(|(i, _)| (name.starts_with('.') || !code[..i].ends_with(word)) && !code[i + name.len()..].starts_with(word)))
}

#[test]
fn the_guard_of_switched_off_content_finds_every_way_to_it() {
    for code in ["for i in prj.switched_off() {", "page.switched_off.push(s);", "prj.whole_pages().count()", "pg.switched_off_items().iter()", "options::switched_off_in(&pages, o)"] {
        assert!(reads_switched_off(code), "{code}");
    }
    for code in ["let switched_off = command.is_none();", "if switched_off {", "self.switched_off_hint()", "prj.pages.iter()"] {
        assert!(!reads_switched_off(code), "{code}");
    }
}

/// Releases and safety sign-offs stay with a person because every way of changing a project asks one gate
/// (`openecraft_core::signoff`). A new caller that puts steps or states into a project belongs here, with how many of its
/// calls there are and how it asks the gate or why it need not.
#[test]
fn every_way_of_changing_a_project_asks_the_gate_of_the_sign_offs() {
    const WAYS: [(&str, usize, &str); 10] = [
        ("cli/src/session.rs", 5, "edit_typed asks `settle_step`; the others take what the files or the journal of the project say, its working copy or its ID"),
        ("cli/src/session/hosting.rs", 2, "a step of another program of this computer, which asked the gate before it sent it; what the journal and the files hold"),
        ("crates/openecraft-api/src/host.rs", 2, "a command and a batch ask `settle_step`"),
        ("crates/openecraft-model/src/engine.rs", 1, "the engine itself"),
        ("crates/openecraft-model/src/history.rs", 4, "the undo history itself"),
        ("crates/openecraft-remote/src/remote.rs", 3, "states of the project server, whose steps asked the gate where they were made"),
        ("crates/openecraft-session/src/session.rs", 8, "commit_checked asks `settle_step`; the pages of report blocks follow a step; the others take what the files or a server say, the working copy or the ID"),
        ("crates/openecraft-session/src/session/local.rs", 3, "states of the program that has the project open, whose steps asked the gate where they were made; the files another program changed"),
        ("openecraft/src/app/files.rs", 1, "the files of the project another program changed"),
        ("openecraft/src/app/remote_ui.rs", 1, "the next object ID of the project server"),
    ];
    let mut found: std::collections::BTreeMap<String, usize> = Default::default();
    for p in all_rust_files().into_iter().filter(|p| !is_test_file(p)) {
        let n = std::fs::read_to_string(&p).unwrap().lines().filter(|l| changes_a_project(&code_of(l))).count();
        if n > 0 {
            found.insert(display(&p), n);
        }
    }
    let listed: std::collections::BTreeMap<String, usize> = WAYS.iter().map(|(file, n, _)| (file.to_string(), *n)).collect();
    assert_eq!(found, listed, "a way of changing a project asks `openecraft_core::signoff::settle_step` before its step is made and is listed here, with the number of its calls and the reason");
}

/// Whether a line of code puts a step or a state into a project and its undo history.
fn changes_a_project(code: &str) -> bool {
    const CALLS: [&str; 10] = [".track_ops(", ".try_track_ops(", ".track_told(", "history.rebase(", "h.rebase(", "self.rebase(", ".rebase_over(", "ession.sync(", ".sync_others(", "ession.take_in_kept("];
    CALLS.iter().any(|c| code.contains(c)) || code.contains("self.sync(all)") || code.contains("self.sync(|_|")
}

#[test]
fn the_guard_of_the_sign_offs_finds_the_calls() {
    for code in ["h.track_ops(&next, ops, command)", "self.history.try_track_ops(&self.prj, ops, command)", "h.track_told(&next, ops, command)", "session.sync(|p| p.clone());", "history.rebase_over(prj, &after, &after, None);"] {
        assert!(changes_a_project(code), "{code}");
    }
    for code in ["label.rebase(&w, target.a, target.b);", "nets.sync(&prj);", "pub fn track_ops(&mut self)"] {
        assert!(!changes_a_project(code), "{code}");
    }
}

/// What a program writes into a project file or a setting beside the steps of a session: each place says why no sign-off is
/// completed there. A new one compares the project before and after (`signoff::settle_file`).
#[test]
fn every_place_of_a_program_that_writes_a_project_file_is_listed() {
    const PLACES: [(&str, usize, &str); 20] = [
        ("cli/src/session.rs", 3, "the open project saved as it is: its steps asked the gate, and `may_replace` and `may_overwrite` which file an agent may write over"),
        ("cli/src/session/hosting.rs", 1, "a file of the tests"),
        ("cli/src/tools.rs", 1, "`write_output`: the output of tools, never over a project"),
        ("cli/src/tools/collected_files.rs", 1, "a new file, never over one that exists"),
        ("cli/src/tools/config.rs", 1, "a setting of the computer; the name a person signs with is refused (`signoff::persons_setting`)"),
        ("cli/src/tools/files.rs", 5, "damaged files of a folder from its own backup and history, for an agent only as last saved; the schemas of the files"),
        ("cli/src/tools/library.rs", 1, "the file of a symbol in a library folder"),
        ("cli/src/tools/management.rs", 17, "batch_project_properties asks `settle_file`; merge_project_file is refused to agents; the others write a project as it is, copied, archived, restored, converted or reorganized, or the part taken out of it, an agent to a new file only"),
        ("cli/src/tools/reports.rs", 1, "output_reports asks `settle_file`"),
        ("cli/src/tools/sheets.rs", 2, "a title block, through `write_output`"),
        ("cli/src/tools/vault.rs", 2, "a file of the vault, for an agent a new one only; the open project sent to the vault as it is"),
        ("cli/src/tools/workspaces.rs", 7, "the window layouts, never over a project"),
        ("crates/openecraft-api/src/builtin/routing/hand_laid.rs", 1, "a file of the tests"),
        ("crates/openecraft-api/src/install.rs", 2, "the files of a plugin"),
        ("crates/openecraft-assistant/src/program.rs", 1, "the settings of an agent program"),
        ("crates/openecraft-git/src/conflicts.rs", 3, "the side a person chose for a file in conflict, in the Git pane"),
        ("crates/openecraft-git/src/merge_check.rs", 1, "compares two states, writes nothing"),
        ("crates/openecraft-git/src/run.rs", 1, "the input of git in a scratch folder"),
        ("crates/openecraft-git/src/setup.rs", 1, "the hook of a repository"),
        ("crates/openecraft-git/src/sync.rs", 1, "a scratch copy of the index of git"),
    ];
    let mut found: std::collections::BTreeMap<String, usize> = Default::default();
    for dir in ["cli/src", "crates/openecraft-api/src", "crates/openecraft-assistant/src", "crates/openecraft-git/src"] {
        for p in rust_files(&root().join(dir)).into_iter().filter(|p| !is_test_file(p) && !p.ends_with("testing.rs") && !p.ends_with("stand_in.rs")) {
            let n = std::fs::read_to_string(&p).unwrap().lines().filter(|l| writes_a_project_file(&code_of(l))).count();
            if n > 0 {
                found.insert(display(&p), n);
            }
        }
    }
    let listed: std::collections::BTreeMap<String, usize> = PLACES.iter().map(|(file, n, _)| (file.to_string(), *n)).collect();
    assert_eq!(found, listed, "a program that writes a project file asks `openecraft_core::signoff::settle_file` with the project before and after, or is listed here with the reason");
}

/// Whether a line of code writes a project file, or makes its content, or writes a setting of the computer.
fn writes_a_project_file(code: &str) -> bool {
    const CALLS: [&str; 18] = ["fs::write(", " write(", "write_atomic(", "save_file(", "FolderStore::create", "FolderStore::save_to(", "FolderStore::replace_at(", ".checked_json()", "write_copy(", "copy_into(", "layout::reorganize(", "merge_file(", "repair::plan(", ".apply_on_disk(", ".apply_to_file(", "output_to_file(", "places::set_setting_level(", "restore::restore("];
    !code.contains("fn ") && CALLS.iter().any(|c| code.contains(c))
}

/// Files outside the model that ask for the IEC symbol of a key without the project: the letter codes, of shipped
/// symbols only (a copy gets its class when it is made), and an example that looks for a device it has just drawn.
const SYMBOLS_WITHOUT_PROJECT: &[&str] = &["crates/openecraft-core/src/sample/metering.rs", "crates/openecraft-design/src/letter_codes.rs"];

/// The line asks for a symbol by the key it is placed with: a copy of it in the project has another key.
fn compares_symbol_keys(line: &str) -> bool {
    let code = line.trim_start();
    let named = |start: &str| code.match_indices(start).any(|(i, _)| !code[i + start.len()..].starts_with("user:"));
    !code.starts_with("//")
        && (code.contains("iec_equivalent(")
            || named(".sym == \"")
            || named(".sym != \"")
            || named(".sym.starts_with(\"")
            || code.contains("(&s.sym.as_str())")
            || code.contains("matches!(s.sym.as_str(),")
            || code.contains("match s.sym.as_str()"))
}

/// What a device is comes from `Project::origin_symbol`, which follows the copies a project has of the shipped symbols:
/// a comparison with the key alone takes a copied symbol for something else (#2627).
#[test]
fn symbols_are_told_by_what_they_are_copies_of() {
    let compares = |text: &str| text.lines().any(compares_symbol_keys);
    let found: Vec<String> = all_rust_files()
        .iter()
        .filter(|f| !is_test_file(f) && !display(f).starts_with("crates/openecraft-model/"))
        .flat_map(|f| {
            let name = display(f);
            let text = std::fs::read_to_string(f).unwrap();
            text.lines().enumerate().filter(|(_, l)| compares_symbol_keys(l)).map(|(i, _)| format!("{name}:{}", i + 1)).collect::<Vec<_>>()
        })
        .filter(|at| !SYMBOLS_WITHOUT_PROJECT.iter().any(|n| at.starts_with(n)))
        .collect();
    assert_pins_in_use(SYMBOLS_WITHOUT_PROJECT, compares);
    assert!(found.is_empty(), "ask Project::origin_symbol for what a symbol is, in:\n{}", found.join("\n"));
}

#[test]
fn the_symbol_guard_finds_comparisons_with_a_key() {
    for bad in ["if s.sym == \"lamp\" {", "matches!(s.sym.as_str(), \"jbox\" | \"jbox3\")", "let key = symbols::iec_equivalent(&s.sym).unwrap_or(&s.sym);", ".any(|s| s.sym.starts_with(\"plcbox\"))"] {
        assert!(compares_symbol_keys(bad), "{bad}");
    }
    for good in ["// s.sym == \"lamp\"", "prj.origin_symbol(&s.sym) == \"lamp\"", "s.sym.starts_with(\"user:ema:\")", "s.sym == key"] {
        assert!(!compares_symbol_keys(good), "{good}");
    }
}
