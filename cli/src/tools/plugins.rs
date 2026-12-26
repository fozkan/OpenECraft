//! Plugins: the loaded plugins with what they add (their commands are tools of their own).

use super::{optional, param, Args, Kind, Tool};
use crate::parts_server::{Http, Transport};
use crate::session::Session;
use openecraft_api::install::{Installed, Installer};
use openecraft_api::trust::{brief, candidate, one_line, Candidate, Gate, Verdict};
use openecraft_api::{coded, ErrorKind, Origin};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_plugin_trust::answers::{self, Answer};
use openecraft_plugin_trust::files::Files;
use openecraft_plugin_trust::signature::{self, SecretKey};
use openecraft_plugin_trust::{Company, Trust};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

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
    help: tr_const!("Installs an external plugin on this computer from a Git repository (its newest version tag), a folder or a ZIP archive; the command line loads it once the user trusts it (plugin_trust); a program runs with the rights of the user, a WASM plugin in a sandbox"),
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
    name: "plugin_trust",
    help: tr_const!("Shows the external plugins of this computer and what they may do, and keeps with digest that the user trusts one, or with decline that not; an update has another digest and asks again"),
    params: &[
        optional("id", Kind::Str, tr_const!("Id of the plugin (default: all)")),
        optional("digest", Kind::Str, tr_const!("Digest of the plugin as shown: the answer is for exactly this content")),
        optional("decline", Kind::Bool, tr_const!("Do not trust the plugin: it is not loaded, and no note asks again")),
    ],
    needs_project: false,
    run: plugin_trust,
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
pub const MANAGE: [&str; 7] = ["plugin_install", "plugin_list", "plugin_update", "plugin_uninstall", "plugin_key", "plugin_sign", "plugin_trust"];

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

/// What the company chose; nothing, with why, of a file that cannot be read.
fn company_of(s: &Session) -> (Company, Option<String>) {
    match s.company_plugins.as_deref().map_or(Ok(Company::default()), Company::read) {
        Ok(company) => (company, None),
        Err(e) => (Company::default(), Some(e)),
    }
}

/// What the company chose and the answers of the user; those of a file that cannot be read are missing, so its plugins ask.
fn trust_of(s: &Session) -> (Trust, Option<String>) {
    let read = s.trusted_plugins.as_deref().map_or(Ok(Vec::new()), answers::read);
    let error = read.as_ref().err().cloned();
    let trust = Trust { answers: answers::by_digest(&read.unwrap_or_default()), ..Default::default() };
    (company_of(s).0.with(trust), error)
}

/// The folders whose plugins need an answer of the user.
fn folders(s: &Session) -> Vec<PathBuf> {
    s.plugin_folders.iter().cloned().chain(s.plugins_dir.clone().filter(|d| d.is_dir())).collect()
}

/// Installs what the company chose, then loads the external plugins it or the user trusts, and those of the folder `named` in
/// the command itself, which is the answer for this run. What to tell the user: errors, and once for each plugin nobody
/// answered for. `patience`: how long to wait for a source of the company, none for as long as an installation may take.
pub fn load(s: &mut Session, named: Option<&Path>, patience: Option<Duration>) -> Vec<String> {
    let (company, unread) = company_of(s);
    let mut notes: Vec<String> = unread.into_iter().collect();
    if let (false, Ok(installer)) = (company.plugins.is_empty(), installer(s)) {
        let installer = match patience {
            Some(patience) => installer.within(patience),
            None => installer,
        };
        notes.extend(company.install(&installer).notes);
    }
    let (trust, error) = trust_of(s);
    for dir in folders(s) {
        s.plugins.load_dir(&dir, &trust);
    }
    if let Some(dir) = named {
        s.plugins.load_dir(dir, &company.with(Trust::signatures_only()));
    }
    let asks = s.plugins.held_plugins.iter().filter(|h| !h.question.declined).map(|h| {
        let id = brief(&h.plugin.info.id);
        tr_fmt!("The plugin {} in {} is not loaded, because you have not said yet whether you trust it: openecraft-cli plugin trust {}", id, one_line(&h.plugin.dir.display().to_string()), id)
    });
    notes.extend(error.into_iter().chain(s.plugins.errors.iter().cloned()).chain(asks));
    notes
}

/// What an agent must not write: a plugin of the folders loaded, the answers of the user, what the company chose and
/// the plugins the editor keeps.
pub fn kept_from_agents(s: &Session, named: Option<&Path>) -> crate::mcp::Limits {
    let mut plugins: Vec<PathBuf> = s.plugins_dir.clone().into_iter().chain(s.plugin_folders.iter().cloned()).chain(named.map(Path::to_path_buf)).collect();
    // A plugin linked into one of the folders lies elsewhere.
    plugins.extend(plugins.clone().iter().filter_map(|d| openecraft_api::plugin_dirs(d).ok()).flatten());
    crate::mcp::Limits { root: None, plugins, answers: s.trusted_plugins.iter().chain(&s.company_plugins).chain(&s.editor_plugins).cloned().collect() }
}

/// A plugin as `plugin_trust` shows it, without starting it.
struct Look {
    plugin: Candidate,
    /// `trusted`, `declined`, `unanswered` or `refused`.
    state: &'static str,
    digest: Option<String>,
    signed_by: Option<String>,
    /// An answer of the user changes nothing.
    by_company: bool,
    error: Option<String>,
}

fn look(trust: &Trust, dir: &Path) -> Result<Look, String> {
    let plugin = candidate(dir)?;
    let files = Files::read(dir);
    let signed_by = files.as_ref().ok().and_then(|f| signature::signer(dir, f).ok().flatten()).map(|k| k.text());
    let digest = files.ok().map(|f| f.digest().to_string());
    let (state, error) = match trust.verdict(&plugin) {
        Verdict::Load(_) => ("trusted", None),
        Verdict::Ask(q) if q.declined => ("declined", None),
        Verdict::Ask(_) => ("unanswered", None),
        Verdict::Refuse(e) => ("refused", Some(e)),
    };
    let by_company = trust.decided_by_company(&plugin.info.id, dir);
    Ok(Look { plugin, state, digest, signed_by, by_company, error })
}

fn plugin_trust(s: &mut Session, a: &Args) -> Result<Value, String> {
    if s.origin == openecraft_core::engine::Origin::Mcp {
        return Err(coded(ErrorKind::Refused, tr("Only the user says which plugins to trust, on the command line").to_string()));
    }
    let (trust, error) = trust_of(s);
    if let Some(e) = error {
        return Err(e);
    }
    // Why a plugin of the company asks like others.
    let (mut found, mut errors) = (Vec::new(), company_of(s).1.into_iter().collect::<Vec<String>>());
    for dir in folders(s) {
        let dirs = openecraft_api::plugin_dirs(&dir).unwrap_or_else(|e| {
            errors.push(e);
            Vec::new()
        });
        for dir in dirs {
            match look(&trust, &dir) {
                Ok(l) if a.str("id").is_none_or(|id| id == l.plugin.info.id) => found.push(l),
                Ok(_) => {}
                Err(e) => errors.push(e),
            }
        }
    }
    if let (Some(id), true) = (a.str("id"), found.is_empty()) {
        return Err(coded(ErrorKind::NotFound, [vec![tr_fmt!("Unknown plugin: {}", id)], errors].concat().join("\n")));
    }
    let Some(digest) = a.str("digest").map(str::trim) else {
        if a.flag("decline") {
            return Err(tr("Name the digest of the plugin, which plugin trust shows").to_string());
        }
        let records = installer(s).and_then(|i| i.installed()).unwrap_or_default();
        let source = |l: &Look| records.iter().find(|r| s.plugins_dir.as_ref().is_some_and(|d| d.join(&r.id) == l.plugin.dir)).map(|r| r.source.clone());
        let list: Vec<Value> = found.iter().map(|l| question(l, source(l))).collect();
        return Ok(json!({ "plugins": list, "errors": errors }));
    };
    let of = found.iter().find(|l| l.digest.as_deref().is_some_and(|d| d.eq_ignore_ascii_case(digest)));
    let l = of.ok_or_else(|| coded(ErrorKind::NotFound, tr("No plugin has this digest: its files may have changed since it was shown").to_string()))?;
    if let Some(e) = &l.error {
        return Err(e.clone());
    }
    if l.by_company {
        return Err(coded(ErrorKind::Refused, tr("Your company decides about this plugin: your answer would change nothing").to_string()));
    }
    let path = s.trusted_plugins.as_ref().ok_or_else(|| tr("No data folder on this computer to keep the answer in").to_string())?;
    let (id, trusted) = (brief(&l.plugin.info.id), !a.flag("decline"));
    answers::keep(path, Answer { digest: l.digest.clone().unwrap_or_default(), trusted, id: id.clone(), version: brief(&l.plugin.info.version) })?;
    Ok(json!({ "id": id, "digest": l.digest, "trust": if trusted { "trusted" } else { "declined" } }))
}

/// What the user has to know about a plugin to answer for it. All texts are those of the plugin.
fn question(l: &Look, source: Option<String>) -> Value {
    let (p, id) = (&l.plugin, brief(&l.plugin.info.id));
    let mut v = json!({
        "id": id,
        "name": brief(openecraft_api::params::text(&p.info.name)),
        "version": brief(&p.info.version),
        "says_its_author_is": brief(&p.author),
        "folder": one_line(&p.dir.display().to_string()),
        "source": source.map(|s| one_line(&s)),
        "starts": p.run.iter().map(|a| one_line(a)).collect::<Vec<_>>(),
        "may": p.abilities.text(),
        "signed_by_key": l.signed_by,
        "digest": l.digest,
        "trust": l.state,
    });
    if l.by_company {
        v["decided_by_company"] = json!(true);
    }
    match (&l.error, &l.digest) {
        (Some(e), _) => v["error"] = json!(e),
        _ if l.by_company => {}
        (None, Some(digest)) if l.state != "trusted" => v["to_trust_it"] = json!(format!("openecraft-cli plugin trust {id} --digest {digest}")),
        (None, Some(digest)) => v["to_withdraw_it"] = json!(format!("openecraft-cli plugin trust {id} --digest {digest} --decline")),
        _ => {}
    }
    v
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
    let digest = signature::sign(Path::new(a.req("folder")), &key)?;
    Ok(json!({ "folder": a.req("folder"), "digest": digest, "public_key": key.public().text() }))
}

fn shown(s: &Session, installer: &Installer, plugin: &Installed) -> Value {
    let mut v = json!(plugin);
    let dir = installer.plugin_dir(&plugin.id);
    v["path"] = dir.display().to_string().into();
    match look(&trust_of(s).0, &dir) {
        Ok(l) => {
            v["trust"] = l.state.into();
            if let Some(e) = l.error {
                v["error"] = e.into();
            }
        }
        Err(e) => v["error"] = e.into(),
    }
    v
}

fn plugin_install(s: &mut Session, a: &Args) -> Result<Value, String> {
    by_the_user(s)?;
    let installer = installer(s)?;
    let plugin = installer.install(a.req("source"), a.str("folder").unwrap_or_default(), a.str("version"))?;
    Ok(shown(s, &installer, &plugin))
}

fn plugin_list(s: &mut Session, a: &Args) -> Result<Value, String> {
    let installer = installer(s)?;
    let mut out = Vec::new();
    for plugin in installer.installed()? {
        let mut v = shown(s, &installer, &plugin);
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
        return Ok(json!({ "updated": updated.iter().map(|p| shown(s, &installer, p)).collect::<Vec<_>>() }));
    }
    if a.str("version").is_some() {
        return Err(tr("Name the plugin the version is for").to_string());
    }
    let (mut updated, mut errors) = (Vec::new(), Vec::new());
    for plugin in installer.installed()? {
        match installer.update(&plugin.id, None) {
            Ok(new) => updated.extend(new.iter().map(|p| shown(s, &installer, p))),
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
    let held: Vec<Value> = s.plugins.held_plugins.iter().map(|h| json!({ "id": brief(&h.plugin.info.id), "folder": h.plugin.dir.display().to_string(), "trust": if h.question.declined { "declined" } else { "unanswered" } })).collect();
    let mut out = json!({ "plugins": list, "errors": s.plugins.errors });
    if !held.is_empty() {
        out["not_trusted"] = held.into();
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
