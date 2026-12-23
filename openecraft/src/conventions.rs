//! Checks for the project conventions described in `AGENTS.md` (test layout), and the
//! list of source directories the source scans (conventions, glyphs) work on.

use std::path::PathBuf;

/// Workspace root (the parent of the editor crate).
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().expect("workspace root").to_path_buf()
}

/// Source directories of all workspace members (from `[workspace] members` in Cargo.toml).
pub fn source_dirs() -> Vec<PathBuf> {
    let manifest = std::fs::read_to_string(root().join("Cargo.toml")).unwrap();
    let members = manifest.split("members = [").nth(1).and_then(|r| r.split(']').next()).expect("workspace members");
    let dirs: Vec<PathBuf> = members
        .split(',')
        .map(|m| m.trim().trim_matches('"'))
        .filter(|m| !m.is_empty())
        .map(|m| root().join(m).join("src"))
        .collect();
    assert!(dirs.len() >= 2, "workspace members not found");
    dirs
}

use std::collections::{BTreeMap, BTreeSet};

/// Source directory of `openecraft-core`.
pub fn core_src() -> PathBuf {
    root().join("crates/openecraft-core/src")
}

/// Rust sources of a module of `openecraft-core`: its file and the files of its
/// directory (without the test files).
fn module_sources(src: &std::path::Path, module: &str) -> Vec<PathBuf> {
    fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") && path.file_name().is_some_and(|n| n != "tests.rs") {
                out.push(path);
            }
        }
    }
    let mut out = vec![src.join(format!("{module}.rs"))];
    let dir = src.join(module);
    if dir.is_dir() {
        walk(&dir, &mut out);
    }
    out
}

/// First path segments after `crate::` in a source text: `openecraft_core::geom::P` → `geom`,
/// `use crate::{model, netlist::Netlist}` → `model`, `netlist`.
pub fn crate_references(text: &str) -> BTreeSet<String> {
    path_references(text, "crate::")
}

/// First path segments after `prefix` (`crate::` or `openecraft_core::`) in a source text.
pub fn path_references(text: &str, prefix: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    // Comments (also doc links) are not dependencies.
    let code: String = text.lines().filter(|l| !l.trim_start().starts_with("//")).map(|l| format!("{l}\n")).collect();
    let mut rest = code.as_str();
    while let Some(i) = rest.find(prefix) {
        rest = &rest[i + prefix.len()..];
        if let Some(list) = rest.strip_prefix('{') {
            let end = list.find('}').unwrap_or(list.len());
            for item in list[..end].split(',') {
                let first = item.trim().split("::").next().unwrap_or("").trim();
                if !first.is_empty() && first != "self" && first != "*" {
                    out.insert(first.to_string());
                }
            }
        } else {
            let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            if !name.is_empty() {
                out.insert(name);
            }
        }
    }
    out
}

/// The foundation modules `openecraft-core` re-exports from `openecraft-base`
/// (`pub use openecraft_base::{…};` in its `lib.rs`): they stay names core modules refer to.
pub fn base_modules() -> Vec<String> {
    let lib = std::fs::read_to_string(core_src().join("lib.rs")).unwrap();
    let list = lib.split("pub use openecraft_base::{").nth(1).and_then(|r| r.split('}').next()).expect("openecraft_base re-export in lib.rs");
    list.split(',').map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).collect()
}

/// The crates of the project model whose modules `CORE_RULES` pins (roadmap 2.45): the crates
/// `openecraft-core` is split into below it (core re-exports them, `openecraft_core::panel`), core,
/// and the format crates above it. Each takes the modules it uses from the crates below into its
/// root with `use`, so a module names every other one as `crate::name` (or `openecraft_core::name`)
/// wherever it lives. The compiler keeps a crate from referring upwards; the table pins the rest.
pub const CORE_FAMILY: &[&str] = &[
    "openecraft-model",
    "openecraft-design",
    "openecraft-core",
    "openecraft-kicad",
    "openecraft-freecad",
    "openecraft-aml",
    "openecraft-epr",
    "openecraft-epj",
    "openecraft-dxf",
    "openecraft-harness-formats",
    "openecraft-integration",
    "openecraft-pdf",
    "openecraft-dwg",
    "openecraft-visio",
];

/// Source directories of the crates of [`CORE_FAMILY`].
pub fn family_srcs() -> Vec<PathBuf> {
    CORE_FAMILY.iter().map(|c| root().join("crates").join(c).join("src")).collect()
}

/// The modules of the crates of [`CORE_FAMILY`] (declared in their `lib.rs`) with the modules
/// each of them refers to through `crate::…` paths, those of `openecraft-base` included.
pub fn core_module_dependencies() -> BTreeMap<String, BTreeSet<String>> {
    let modules: Vec<(PathBuf, String)> = family_srcs().into_iter().flat_map(|src| declared_modules(&src).into_iter().map(move |m| (src.clone(), m))).collect();
    assert!(modules.len() > 20, "core modules not found in lib.rs");
    let known: Vec<String> = modules.iter().map(|(_, m)| m.clone()).chain(base_modules()).collect();
    let mut out = BTreeMap::new();
    for (src, module) in &modules {
        let mut refs = BTreeSet::new();
        for file in module_sources(src, module) {
            let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            let refs_here = crate_references(&text).into_iter().chain(path_references(&text, "openecraft_core::"));
            refs.extend(refs_here.filter(|r| known.contains(r) && r != module));
        }
        out.insert(module.clone(), refs);
    }
    out
}

/// Source directory of `openecraft-base`.
pub fn base_src() -> PathBuf {
    root().join("crates/openecraft-base/src")
}

/// Source directory of `openecraft-formats`.
pub fn formats_src() -> PathBuf {
    root().join("crates/openecraft-formats/src")
}

/// The modules declared in a `lib.rs`.
fn declared_modules(src: &std::path::Path) -> Vec<String> {
    let lib = std::fs::read_to_string(src.join("lib.rs")).unwrap();
    lib.lines().filter_map(|l| l.trim().strip_prefix("pub mod ").or_else(|| l.trim().strip_prefix("mod "))).map(|m| m.trim_end_matches(';').to_string()).collect()
}

/// The modules of `openecraft-base` with the modules each refers to through `crate::…`.
pub fn base_module_dependencies() -> BTreeMap<String, BTreeSet<String>> {
    let modules = declared_modules(&base_src());
    modules
        .iter()
        .map(|m| {
            let refs = module_sources(&base_src(), m).iter().flat_map(|f| crate_references(&std::fs::read_to_string(f).unwrap())).filter(|r| modules.contains(r) && r != m).collect();
            (m.clone(), refs)
        })
        .collect()
}

/// The modules of `openecraft-formats` with what each refers to: the modules of
/// `openecraft-core` (also its re-exports of `openecraft-base`) by name, its own
/// modules as `crate::name`.
pub fn formats_module_dependencies() -> BTreeMap<String, BTreeSet<String>> {
    let modules = declared_modules(&formats_src());
    let core: Vec<String> = declared_modules(&core_src()).into_iter().chain(base_modules()).collect();
    modules
        .iter()
        .map(|m| {
            let mut refs = BTreeSet::new();
            for f in module_sources(&formats_src(), m) {
                let text = std::fs::read_to_string(&f).unwrap();
                refs.extend(path_references(&text, "openecraft_core::").into_iter().filter(|r| core.contains(r)));
                refs.extend(crate_references(&text).into_iter().filter(|r| modules.contains(r) && r != m).map(|r| format!("crate::{r}")));
            }
            (m.clone(), refs)
        })
        .collect()
}

/// The methods called on every `DragValue::new(…)` of a source text, with the line it
/// starts on: `DragValue::new(&mut v).range(0..=9).suffix(" mm")` → `range`, `suffix`.
pub fn drag_value_chains(text: &str) -> Vec<(usize, Vec<String>)> {
    const NEEDLE: &str = "DragValue::new(";
    let s = text.as_bytes();
    // After the closing parenthesis of the one opened before `i`.
    let closing = |mut i: usize| {
        let mut depth = 1;
        while depth > 0 && i < s.len() {
            match s[i] {
                b'"' => {
                    i += 1;
                    while i < s.len() && s[i] != b'"' {
                        i += if s[i] == b'\\' { 2 } else { 1 };
                    }
                }
                b'\'' if s.get(i + 2) == Some(&b'\'') => i += 2,
                b'\'' if s.get(i + 1) == Some(&b'\\') && s.get(i + 3) == Some(&b'\'') => i += 3,
                b'/' if s.get(i + 1) == Some(&b'/') => {
                    while i < s.len() && s[i] != b'\n' {
                        i += 1;
                    }
                }
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            i += 1;
        }
        i.min(s.len())
    };
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = text[at..].find(NEEDLE) {
        let start = at + found;
        let line_start = text[..start].rfind('\n').map_or(0, |n| n + 1);
        at = start + NEEDLE.len();
        if text[line_start..start].trim_start().starts_with("//") {
            continue;
        }
        let mut i = closing(at);
        let mut methods = Vec::new();
        loop {
            loop {
                while i < s.len() && s[i].is_ascii_whitespace() {
                    i += 1;
                }
                if !s[i..].starts_with(b"//") {
                    break;
                }
                i += s[i..].iter().take_while(|c| **c != b'\n').count();
            }
            if s.get(i) != Some(&b'.') {
                break;
            }
            let name_end = i + 1 + s[i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count();
            if s.get(name_end) != Some(&b'(') {
                break;
            }
            methods.push(text[i + 1..name_end].to_string());
            i = closing(name_end + 1);
        }
        out.push((text[..start].matches('\n').count() + 1, methods));
        at = i.max(at);
    }
    out
}

#[cfg(test)]
mod tests;
