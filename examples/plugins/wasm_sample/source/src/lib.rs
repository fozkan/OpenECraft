//! Example WASM plugin for OpENECraft (docs/plugins.md, "WASM plugins"). Build it with
//! `cargo build --release --target wasm32-unknown-unknown` and copy the module beside `plugin.json`.

use serde_json::{json, Value};

/// Gives the host the address it writes a request of `len` bytes to.
#[no_mangle]
pub extern "C" fn oec_alloc(len: usize) -> *mut u8 {
    Box::leak(vec![0; len].into_boxed_slice()).as_mut_ptr()
}

/// Answers the request at `address`: the address of the answer in the upper 32 bits, its length in the lower ones.
/// Nothing is freed: every request gets a new instance of the module.
///
/// # Safety
/// The host calls it with the address of [`oec_alloc`] and the length it asked for.
#[no_mangle]
pub unsafe extern "C" fn oec_request(address: *const u8, len: usize) -> u64 {
    let request = std::slice::from_raw_parts(address, len);
    let answer = match serde_json::from_slice(request) {
        Ok(request) => answer(request).unwrap_or_else(|e| json!({ "error": e })),
        Err(e) => json!({ "error": e.to_string() }),
    };
    let answer = Box::leak(answer.to_string().into_bytes().into_boxed_slice());
    ((answer.as_ptr() as u64) << 32) | answer.len() as u64
}

fn answer(mut request: Value) -> Result<Value, String> {
    match (request["method"].as_str().unwrap_or_default(), request["name"].as_str().unwrap_or_default()) {
        ("describe", _) => Ok(json!({
            "checks": [{
                "name": "parts_without_manufacturer",
                "title": "Parts without manufacturer",
                "explanation": "The part has no manufacturer. Enter it in the part, so that the parts list can be ordered from.",
                "reads": ["parts"],
            }],
            "reports": [{ "name": "symbols_per_page", "title": "Symbols per page", "reads": ["pages"], "graphics": false }],
            "commands": [{ "name": "tidy_page_names", "help": "Removes spaces around the names of the pages", "effect": "change", "graphics": false }],
        })),
        ("check", "parts_without_manufacturer") => {
            let parts = list(&request["project"]["parts"]);
            let missing = parts.iter().filter(|p| p["manufacturer"].as_str().unwrap_or_default().trim().is_empty());
            let issues: Vec<Value> = missing
                .map(|p| {
                    let number = p["number"].as_str().unwrap_or_default();
                    json!({ "severity": "info", "message": format!("Part {number} has no manufacturer"), "discriminator": number })
                })
                .collect();
            Ok(json!({ "issues": issues }))
        }
        ("report", "symbols_per_page") => {
            let pages = list(&request["project"]["pages"]);
            let rows: Vec<Value> = pages.iter().map(|p| json!([p["name"].as_str().unwrap_or_default(), list(&p["symbols"]).len().to_string()])).collect();
            let targets: Vec<Value> = (0..pages.len()).map(|page| json!({ "page": page })).collect();
            Ok(json!({ "headers": ["Page", "Symbols"], "rows": rows, "targets": targets }))
        }
        ("command", "tidy_page_names") => {
            let mut project = request["project"].take();
            let mut changed = 0;
            for page in project["pages"].as_array_mut().into_iter().flatten() {
                let name = page["name"].as_str().unwrap_or_default();
                if name != name.trim() {
                    page["name"] = name.trim().into();
                    changed += 1;
                }
            }
            if changed == 0 {
                return Ok(json!({ "result": { "changed": 0 } }));
            }
            Ok(json!({ "result": { "changed": changed }, "project": project }))
        }
        (method, name) => Err(format!("Unknown request {method} {name}")),
    }
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
