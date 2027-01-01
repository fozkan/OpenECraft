//! Quick cable renaming from the schematic and the cable navigator.

use crate::remote::Remote;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::{collab::{self, ProjectRight, Target}, model::*, ops};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

pub struct Draft {
    pub id: u64,
    pub old: String,
    pub text: String,
    pub focus: bool,
    pub waiting: bool,
    pub error: Option<String>,
    pub locks: Option<(String, Vec<Target>)>,
}

impl Draft {
    pub fn new(cable: &Cable) -> Self {
        Self { id: cable.id, old: cable.tag.clone(), text: cable.tag.clone(), focus: true, waiting: false, error: None, locks: None }
    }

    pub fn prepare(&self, prj: &Project) -> Result<Project, String> {
        if !prj.cables.iter().any(|c| c.id == self.id && c.tag == self.old) {
            return Err(tr("The cable changed while this dialog was open. Reopen it to rename the cable.").into());
        }
        let mut next = prj.clone();
        ops::rename_project_cable(&mut next, self.id, &self.text)?;
        Ok(next)
    }

    pub fn cancel(&mut self, remote: &mut Remote) {
        if let Some((session, targets)) = self.locks.take() { remote.cancel_locks(&session, targets); }
    }

    pub fn request_locks(&mut self, remote: &mut Remote, targets: Vec<Target>) {
        if let Some(sh) = &remote.shared {
            let acquired = targets.iter().copied().filter(|t| !sh.owns(*t) && !sh.requested.contains(t)).collect();
            self.locks = Some((sh.session.session.clone(), acquired));
        }
        remote.lock(targets);
        self.waiting = true;
    }
}

/// Only a single, unambiguous cable-bearing selection is a rename target.
pub fn selected(prj: &Project, page: usize, ids: &BTreeSet<u64>) -> Option<u64> {
    if ids.len() != 1 { return None; }
    let id = *ids.first()?;
    let pg = prj.pages.get(page)?;
    let tag = pg.cable_defs.iter().find(|c| c.id == id).map(|c| c.cable.as_str())
        .or_else(|| pg.wires.iter().find(|w| w.id == id).map(|w| w.cable.as_str()))
        .or_else(|| pg.symbols.iter().find(|s| s.id == id)?.values.get("function.cable").map(String::as_str))?;
    prj.cable(tag).map(|c| c.id)
}

/// Acquire every changed target before applying a rename, so a rejected page lock
/// cannot leave a renamed inventory with references under the old name.
pub fn locks(remote: &Remote, before: &Project, after: &Project) -> Result<Vec<Target>, String> {
    let Some(shared) = &remote.shared else { return Ok(Vec::new()); };
    if !remote.online() { return Err(tr("Reconnect to the project server before renaming this cable.").into()); }
    let mut free = Vec::new();
    for target in collab::changes(before, after) {
        let right = match target { Target::Project => ProjectRight::EditProject, Target::Page(_) => ProjectRight::EditPages };
        if !remote.may(right) { return Err(tr("Renaming this cable requires permission to edit the project data and all affected pages.").into()); }
        if let Some(holder) = shared.holder(target) {
            return Err(tr_fmt!("{} (locked by {})", Remote::describe(before, target), shared.named(&holder.user)));
        }
        if !shared.owned().contains(target) { free.push(target); }
    }
    Ok(free)
}

/// Whether a cable can be renamed: the command of the properties plugin is there.
pub fn can_rename(plugins: &Plugins) -> bool {
    plugins.command("rename_cable").is_some()
}

/// Why no cable can be renamed: the command is missing.
pub fn plugin_off() -> String {
    tr("The plugin Properties is switched off").into()
}

/// Renames the cable of `draft` by the command `rename_cable` of the properties plugin, as one undo step (an edit
/// still open committed first). Gives the new tag. The cable is named by its id, so one of several cables that share
/// a tag (old files) is renamed too. A cable that is not the draft's any more (its id with its tag) or a tag refused
/// changes nothing and makes no step; so does the plugin switched off.
pub fn rename_step(session: &mut Session, plugins: &Plugins, draft: &Draft) -> Result<String, String> {
    if plugins.command("rename_cable").is_none() {
        return Err(plugin_off());
    }
    if !session.prj.cables.iter().any(|c| c.id == draft.id && c.tag == draft.old) {
        return Err(tr("The cable changed while this dialog was open. Reopen it to rename the cable.").into());
    }
    let answer = super::plugins_ui::run_named(session, plugins, "rename_cable", serde_json::json!({ "cable": draft.old, "tag": draft.text, "id": draft.id }))?;
    Ok(answer["tag"].as_str().unwrap_or(draft.text.trim()).to_string())
}
