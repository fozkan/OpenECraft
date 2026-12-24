//! Plugins: the loaded plugins with what they add (their commands are tools of their own).

use super::{optional, param, Args, Kind, Tool};
use crate::parts_server::{Http, Transport};
use crate::session::Session;
use openecraft_api::install::{Installed, Installer};
use openecraft_api::{coded, ErrorKind, Origin};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_plugin_trust::signature::SecretKey;
use serde_json::{json, Value};

pub static TOOLS: &[Tool] = &[Tool {
    name: "plugins",
    help: tr_const!("Loaded plugins (built-in and from the plugin folders of --plugins / OPENECRAFT_PLUGINS) with their commands, checks, reports and exports; enables or disables one for this session"),
    params: &[
        optional("enable", Kind::Str, tr_const!("Id of the plugin to enable")),
        optional("disable", Kind::Str, tr_const!("Id of the plugin to disable")),
    ],
    needs_project: false,
    run: plugins,
}, Tool {
    name: "plugin_pane",
    help: tr_const!("The table a pane of a plugin shows of the open project (the panes: plugins)"),
    params: &[param("name", Kind::Str, tr_const!("Name of the pane"))],
    needs_project: true,
    run: plugin_pane,
}, Tool {
    name: "plugin_install",
    help: tr_const!("Installs an external plugin on this computer from a Git repository (its newest version tag), a folder or a ZIP archive; it is loaded from the next start on and runs with the rights of the user"),
    params: &[
        param("source", Kind::Str, tr_const!("Address or path of the Git repository (a folder of it may follow: <repository>/folder), folder or ZIP archive")),
        optional("folder", Kind::Str, tr_const!("Folder of the plugin in the source")).no_file(),
        optional("version", Kind::Str, VERSION),
    ],
    needs_project: false,
    run: plugin_install,
}, Tool {
    name: "plugin_list",
    help: tr_const!("Lists the plugins installed with plugin_install, with their version and source"),
    params: &[optional("check", Kind::Bool, tr_const!("Also ask the sources for newer versions"))],
    needs_project: false,
    run: plugin_list,
}, Tool {
    name: "plugin_update",
    help: tr_const!("Updates an installed plugin, or all of them, to the newest version of its source; a version that does not run with this OpenECraft is refused and the installed one stays"),
    params: &[optional("id", Kind::Str, tr_const!("Id of the plugin (default: all installed ones)")), optional("version", Kind::Str, VERSION)],
    needs_project: false,
    run: plugin_update,
}, Tool {
    name: "plugin_uninstall",
    help: tr_const!("Removes a plugin installed with plugin_install and its folder"),
    params: &[param("id", Kind::Str, tr_const!("Id of the plugin"))],
    needs_project: false,
    run: plugin_uninstall,
}, Tool {
    name: "plugin_key",
    help: tr_const!("Makes a key that signs plugins: writes the secret key to a new file, which nobody else may get, and answers the public key"),
    params: &[param("path", Kind::Str, tr_const!("New file of the secret key, outside the folder of the plugin"))],
    needs_project: false,
    run: plugin_key,
}, Tool {
    name: "plugin_sign",
    help: tr_const!("Signs the plugin in a folder (plugin.sig.json), in a Git repository as it is committed; a plugin changed afterwards is refused until it is signed again"),
    params: &[param("folder", Kind::Str, tr_const!("Folder of the plugin")), param("key", Kind::Str, tr_const!("File of the secret key (plugin_key)"))],
    needs_project: false,
    run: plugin_sign,
}];

const VERSION: &str = tr_const!("Tag of the Git repository (default: the highest version, without tags the default branch)");

/// The tools that install, remove and sign plugins: the command line starts no external plugin for them.
pub const MANAGE: [&str; 6] = ["plugin_install", "plugin_list", "plugin_update", "plugin_uninstall", "plugin_key", "plugin_sign"];

fn download(url: &str) -> Result<Vec<u8>, String> {
    let answer = Http.fetch(&openecraft_client::ehttp::Request::get(url)).map_err(|e| tr_fmt!("Cannot read {}: {}", url, e))?;
    if !answer.ok {
        return Err(tr_fmt!("Cannot read {}: {}", url, format!("HTTP {}", answer.status)));
    }
    Ok(answer.bytes)
}

fn installer(s: &Session) -> Result<Installer<'static>, String> {
    let dir = s.plugins_dir.clone().ok_or_else(|| tr_fmt!("No folder for installed plugins: name one in {}", openecraft_client::places::INSTALLED_PLUGINS_VAR))?;
    let built_in = s.plugins.list().iter().filter(|l| l.origin == Origin::BuiltIn).map(|l| l.info.id.clone());
    Ok(Installer::new(dir, built_in.collect(), &download))
}

/// An installed plugin runs with the rights of the user: an agent, which text it reads may mislead, changes none.
fn by_the_user(s: &Session) -> Result<(), String> {
    if s.origin == openecraft_core::engine::Origin::Mcp {
        return Err(coded(ErrorKind::Refused, tr("Only the command line installs, updates and removes plugins").to_string()));
    }
    Ok(())
}

/// A signature says who stands for a plugin: an agent gives none and gets no key.
fn signed_by_the_user(s: &Session) -> Result<(), String> {
    if s.origin == openecraft_core::engine::Origin::Mcp {
        return Err(coded(ErrorKind::Refused, tr("Only the command line makes keys and signs plugins").to_string()));
    }
    Ok(())
}

fn plugin_key(s: &mut Session, a: &Args) -> Result<Value, String> {
    signed_by_the_user(s)?;
    let path = std::path::absolute(a.req("path")).map_err(|e| e.to_string())?;
    // Where the file will really be, also through a link.
    let parent = path.parent().unwrap_or(&path);
    let folder = std::fs::canonicalize(parent).map_err(|e| tr_fmt!("Cannot read {}: {}", parent.display(), openecraft_i18n::io_error(&e)))?;
    if folder.ancestors().any(|d| d.join(openecraft_api::external::MANIFEST).is_file()) {
        return Err(coded(ErrorKind::Refused, tr("A secret key must not be in the folder of a plugin: it would be passed on with it").to_string()));
    }
    let mut random = [0; 32];
    getrandom::fill(&mut random).map_err(|e| e.to_string())?;
    let key = SecretKey::new(random);
    let mut file = std::fs::OpenOptions::new();
    // Never over a key that signed something already.
    file.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut file, 0o600);
    let written = file.open(&path).and_then(|mut f| std::io::Write::write_all(&mut f, key.text().as_bytes()));
    written.map_err(|e| tr_fmt!("Cannot write {}: {}", path.display(), openecraft_i18n::io_error(&e)))?;
    Ok(json!({ "path": path.display().to_string(), "public_key": key.public().text() }))
}

fn plugin_sign(s: &mut Session, a: &Args) -> Result<Value, String> {
    signed_by_the_user(s)?;
    let read = |path: &str| std::fs::canonicalize(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path, openecraft_i18n::io_error(&e)));
    let (folder, file) = (read(a.req("folder"))?, read(a.req("key"))?);
    if file.starts_with(&folder) {
        return Err(coded(ErrorKind::Refused, tr("A secret key must not be in the folder of a plugin: it would be passed on with it").to_string()));
    }
    let text = std::fs::read_to_string(&file).map_err(|e| tr_fmt!("Cannot read {}: {}", a.req("key"), openecraft_i18n::io_error(&e)))?;
    let key = SecretKey::parse(&text)?;
    let digest = openecraft_plugin_trust::signature::sign(std::path::Path::new(a.req("folder")), &key)?;
    Ok(json!({ "folder": a.req("folder"), "digest": digest, "public_key": key.public().text() }))
}

fn shown(installer: &Installer, plugin: &Installed) -> Value {
    let mut v = json!(plugin);
    v["path"] = installer.plugin_dir(&plugin.id).display().to_string().into();
    v
}

fn plugin_install(s: &mut Session, a: &Args) -> Result<Value, String> {
    by_the_user(s)?;
    let installer = installer(s)?;
    let plugin = installer.install(a.req("source"), a.str("folder").unwrap_or_default(), a.str("version"))?;
    Ok(shown(&installer, &plugin))
}

fn plugin_list(s: &mut Session, a: &Args) -> Result<Value, String> {
    let installer = installer(s)?;
    let mut out = Vec::new();
    for plugin in installer.installed()? {
        let mut v = shown(&installer, &plugin);
        if let Err(e) = openecraft_api::trust::candidate(&installer.plugin_dir(&plugin.id)) {
            v["error"] = e.into();
        }
        // A source that does not answer does not hide the others.
        if a.flag("check") {
            match installer.newer(&plugin.id) {
                Ok(newer) => v["newer"] = json!(newer),
                Err(e) => v["check_error"] = e.into(),
            }
        }
        out.push(v);
    }
    Ok(json!({ "plugins": out }))
}

fn plugin_update(s: &mut Session, a: &Args) -> Result<Value, String> {
    by_the_user(s)?;
    let installer = installer(s)?;
    if let Some(id) = a.str("id") {
        let updated = installer.update(id, a.str("version"))?;
        return Ok(json!({ "updated": updated.iter().map(|p| shown(&installer, p)).collect::<Vec<_>>() }));
    }
    if a.str("version").is_some() {
        return Err(tr("Name the plugin the version is for").to_string());
    }
    let (mut updated, mut errors) = (Vec::new(), Vec::new());
    for plugin in installer.installed()? {
        match installer.update(&plugin.id, None) {
            Ok(new) => updated.extend(new.iter().map(|p| shown(&installer, p))),
            Err(e) => errors.push(json!({ "id": plugin.id, "error": e })),
        }
    }
    if !errors.is_empty() && updated.is_empty() {
        return Err(errors.iter().map(|e| format!("{}: {}", e["id"].as_str().unwrap_or_default(), e["error"].as_str().unwrap_or_default())).collect::<Vec<_>>().join("\n"));
    }
    Ok(json!({ "updated": updated, "errors": errors }))
}

fn plugin_uninstall(s: &mut Session, a: &Args) -> Result<Value, String> {
    by_the_user(s)?;
    let installer = installer(s)?;
    let plugin = installer.uninstall(a.req("id"))?;
    Ok(json!({ "removed": plugin.id, "version": plugin.version }))
}

fn plugin_pane(s: &mut Session, a: &Args) -> Result<Value, String> {
    let pane = s.plugins.pane(a.req("name")).ok_or_else(|| tr_fmt!("Unknown pane: {}", a.req("name")))?.clone();
    let t = (pane.run)(s.project()?)?;
    let headers: Vec<&str> = t.headers.iter().map(openecraft_api::params::text).collect();
    Ok(json!({ "name": pane.name, "title": openecraft_api::params::text(&pane.title), "headers": headers, "rows": t.rows }))
}

fn plugins(s: &mut Session, a: &Args) -> Result<Value, String> {
    for (name, on) in [("enable", true), ("disable", false)] {
        if let Some(id) = a.str(name) {
            if !s.plugins.list().iter().any(|l| l.info.id == id) {
                return Err(tr_fmt!("Unknown plugin: {}", id));
            }
            s.plugins.set_enabled(id, on);
        }
    }
    let names = |v: Vec<&str>| json!(v);
    let list: Vec<Value> = s
        .plugins
        .list()
        .iter()
        .map(|l| {
            let r = &l.registry;
            json!({
                "id": l.info.id,
                "name": l.info.name,
                "version": l.info.version,
                "description": l.info.description,
                "folder": match &l.origin { Origin::BuiltIn => None, Origin::External(dir) => Some(dir.display().to_string()) },
                "enabled": l.enabled,
                "commands": names(r.commands.iter().map(|x| x.name.as_str()).collect()),
                "checks": names(r.checks.iter().map(|x| x.name.as_str()).collect()),
                "reports": names(r.reports.iter().map(|x| x.name.as_str()).collect()),
                "report_steps": names(r.report_steps.iter().map(|x| x.name.as_str()).collect()),
                // The areas of the steps that declare them ([`openecraft_api::output::step_reads`]).
                "report_step_reads": r.report_steps.iter().filter_map(|x| Some((x.name.clone(), openecraft_api::output::step_reads(x)?))).collect::<serde_json::Map<_, _>>(),
                "exports": names(r.exporters.iter().map(|x| x.name.as_str()).collect()),
                "events": r.events.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
                "symbols": r.symbols.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(),
                "panes": r.panes.iter().map(|p| json!({ "name": p.name, "title": openecraft_api::params::text(&p.title), "help": openecraft_api::params::text(&p.help) })).collect::<Vec<_>>(),
                "ribbon": r.ribbon.iter().map(|b| json!({ "command": b.command, "title": openecraft_api::params::text(&b.title), "group": openecraft_api::params::text(&b.group) })).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({ "plugins": list, "errors": s.plugins.errors }))
}

#[cfg(test)]
mod tests;
