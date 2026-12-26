//! The settings of the project checks ("Prüfläufe"): levels, switched off checks,
//! accepted messages and the check scheme file. The built-in checks themselves are
//! registry entries of `openecraft-analysis`.

use crate::issue::{Issue, Severity};
use crate::model::*;

/// Applies the project's check settings to the issues the checks found: changed
/// levels (`Off` removes the message) and accepted messages. The host skips disabled
/// checks before running them ([`is_enabled`]).
pub fn apply_settings(prj: &Project, issues: Vec<Issue>) -> Vec<Issue> {
    use crate::model::checks::Level;
    let s = &prj.check_settings;
    issues
        .into_iter()
        .filter_map(|mut i| {
            match s.level(&i.code()) {
                Some(Level::Off) => return None,
                Some(Level::Error) => i.severity = Severity::Error,
                Some(Level::Warning) => i.severity = Severity::Warning,
                Some(Level::Info) => i.severity = Severity::Info,
                None => {}
            }
            if let Some(a) = acceptance(s, &i) {
                i.accepted = a.holds_for(&i.content_key(), s.reopen_changed);
            }
            Some(i)
        })
        .collect()
}

/// The acceptance stored for the finding `issue` (by its key or the key it had before), whether it
/// still holds or not.
pub fn acceptance<'a>(settings: &'a crate::model::checks::CheckSettings, issue: &Issue) -> Option<&'a crate::model::checks::Accepted> {
    if settings.accepted.is_empty() {
        return None;
    }
    settings.acceptance_of(&issue.finding_key(), issue.former_key().as_deref())
}

/// The check runs (not switched off in the project's check settings).
pub fn is_enabled(prj: &Project, check: &str) -> bool {
    prj.check_settings.is_enabled(check)
}

/// Accepts a message as checked (or takes the acceptance back with `accept` false).
pub fn accept(prj: &mut Project, issue: &Issue, accept: bool, note: &str, user: &str, date: &str) {
    let id = issue.finding_key();
    prj.check_settings.accepted.retain(|a| a.id != id);
    if accept {
        let keyed = issue.former_key().is_some();
        let content = issue.content_key();
        prj.check_settings.accepted.push(crate::model::checks::Accepted { id, message: issue.message(), note: note.into(), user: user.into(), date: date.into(), keyed, content });
    }
}

/// The check scheme of the project as a file: checks switched off and changed message
/// levels (the accepted messages belong to the project and stay out), the form every
/// version reads.
pub fn scheme_json(prj: &Project) -> String {
    let s = &prj.check_settings;
    let scheme = crate::model::checks::CheckSettings { disabled: s.disabled_checks(), levels: s.message_levels(), ..Default::default() };
    serde_json::to_string_pretty(&scheme).unwrap_or_default()
}

/// Takes the checks switched off and the message levels of a scheme file into the scheme the
/// project uses (made when it has none); the accepted messages of the project stay.
pub fn apply_scheme(prj: &mut Project, json: &str) -> Result<(), String> {
    let scheme = scheme_file(json)?;
    prj.check_settings.active_mut();
    take_scheme(&mut prj.check_settings, scheme);
    Ok(())
}

/// Makes the check scheme `name` (a library item) from a scheme file, or gives the one of that
/// name its checks switched off and its message levels (categories and severities stay), and
/// lets the project use it.
pub fn import_scheme(prj: &mut Project, name: &str, json: &str) -> Result<(), String> {
    let scheme = scheme_file(json)?;
    let s = &mut prj.check_settings;
    s.upgrade();
    s.scheme_id = match s.schemes.iter().find(|x| x.name == name) {
        Some(x) => x.id.clone(),
        None => s.add(crate::model::checks::CheckScheme { name: name.to_string(), ..Default::default() }),
    };
    take_scheme(s, scheme);
    Ok(())
}

/// The checks switched off and the message levels of a scheme file.
fn scheme_file(json: &str) -> Result<crate::model::checks::CheckSettings, String> {
    let not_scheme = |e: String| openecraft_i18n::tr_fmt!("Not a check scheme: {}", e);
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| not_scheme(e.to_string()))?;
    // Any other JSON object (a project, a settings scheme) would pass as an empty scheme.
    let Some(map) = value.as_object() else {
        return Err(not_scheme("JSON object expected".into()));
    };
    if let Some(key) = map.keys().find(|k| !SCHEME_KEYS.contains(&k.as_str())) {
        return Err(not_scheme(format!("unknown field `{key}`")));
    }
    serde_json::from_value(value).map_err(|e| not_scheme(e.to_string()))
}

/// Takes the checks switched off and the message levels of `scheme` into the scheme `s` uses.
fn take_scheme(s: &mut crate::model::checks::CheckSettings, scheme: crate::model::checks::CheckSettings) {
    s.upgrade();
    s.set_disabled(&scheme.disabled);
    s.set_levels(scheme.levels);
}

/// The fields of a check scheme file.
const SCHEME_KEYS: [&str; 3] = ["disabled", "levels", "accepted"];

/// Accepted messages that no check reports any more (the object changed or the
/// problem was solved).
pub fn stale_accepted<'a>(prj: &'a Project, issues: &[Issue]) -> Vec<&'a crate::model::checks::Accepted> {
    // One stored by the key a finding had before its check named its objects is not stale: it is rewritten.
    let live: std::collections::HashSet<String> = issues.iter().flat_map(|i| std::iter::once(i.finding_key()).chain(i.former_key())).collect();
    prj.check_settings.accepted.iter().filter(|a| !live.contains(&a.id)).collect()
}

/// Rewrites the accepted messages stored by the key a finding had before its check named its
/// objects and gave a discriminator of its own ([`Issue::former_key`], roadmap 2.34) to the key
/// it has now, so that the acceptance stays when the object is renamed or moved later; one
/// whose new key is accepted already goes. Every one stored by the new key is marked
/// ([`crate::model::checks::Accepted::keyed`]: the project is then written in file format 11), also one
/// accepted by its fingerprint. Gives how many it changed.
pub fn follow_former_keys(prj: &mut Project, issues: &[Issue]) -> usize {
    let accepted = &mut prj.check_settings.accepted;
    if accepted.is_empty() {
        return 0;
    }
    let mut changed = 0;
    for i in issues {
        let Some(former) = i.former_key() else { continue };
        let key = i.finding_key();
        if let Some(at) = accepted.iter().position(|a| a.id == former) {
            if accepted.iter().any(|a| a.id == key) {
                accepted.remove(at);
            } else {
                (accepted[at].id, accepted[at].keyed) = (key.clone(), true);
            }
            changed += 1;
        }
        if let Some(a) = accepted.iter_mut().find(|a| a.id == key && !a.keyed) {
            a.keyed = true;
            changed += 1;
        }
    }
    changed
}

/// Whether [`follow_former_keys`] would change the accepted messages of `prj`.
pub fn former_keys_to_follow(prj: &Project, issues: &[Issue]) -> bool {
    let accepted = &prj.check_settings.accepted;
    // Data of the whole project: a branch limited to a working section leaves it to the project.
    if accepted.is_empty() || prj.branch_limit().is_some() {
        return false;
    }
    let ids: std::collections::HashSet<&str> = accepted.iter().map(|a| a.id.as_str()).collect();
    let unmarked: std::collections::HashSet<&str> = accepted.iter().filter(|a| !a.keyed).map(|a| a.id.as_str()).collect();
    issues.iter().any(|i| i.former_key().is_some_and(|former| ids.contains(former.as_str()) || unmarked.contains(i.finding_key().as_str())))
}

/// The messages as CSV (`Severity;Code;Message;Page;Item;Accepted`).
pub fn issues_csv(prj: &Project, issues: &[Issue]) -> String {
    let cell = |s: &str| if s.contains([';', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let mut out = String::from("Severity;Code;Message;Page;Item;Accepted\n");
    for i in issues {
        let page = i.target.and_then(|t| prj.pages.get(t.0)).map(|p| p.name.clone()).unwrap_or_default();
        let item = i.target.map(|t| t.1).filter(|id| *id != 0).map(|id| id.to_string()).unwrap_or_default();
        out.push_str(&format!("{};{};{};{};{};{}\n", i.severity.key(), cell(&i.code()), cell(&i.message()), cell(&page), item, if i.accepted { "yes" } else { "" }));
    }
    out
}

/// Drops the accepted messages whose last object the step from `before` deleted (roadmap 2.34):
/// the state of a finding goes in the step that deletes what it is about, so that undo brings it
/// back. One with an object left, one about no object and one whose objects were gone before stay
/// (maintenance removes those, `maintenance::remove_resolved_state`). Only a page or what it holds
/// deleted drops a message; `pages`: the pages the step changed, `None` for all. Gives how many it dropped.
pub fn follow(prj: &mut Project, before: &Project, pages: Option<&[u64]>) -> usize {
    use std::collections::HashSet;
    if prj.check_settings.accepted.is_empty() {
        return 0;
    }
    let held = |p: &Project| -> HashSet<u64> {
        p.pages.iter().filter(|pg| pages.is_none_or(|ids| ids.contains(&pg.id))).flat_map(|pg| std::iter::once(pg.id).chain(crate::options::item_ids(pg))).collect()
    };
    let (was, is) = (held(before), held(prj));
    if was.is_subset(&is) {
        return 0;
    }
    // An object not on the pages compared is looked for in the whole project (a plugin may name an enclosure or an item of
    // the layout too), only for a message about an object gone from them.
    let off = prj.ids_off_pages();
    let exists = |id: u64| is.contains(&id) || prj.pages.iter().any(|pg| pg.id == id || crate::options::item_ids(pg).contains(&id)) || off.contains(&id);
    let gone = |key: &str| {
        let ids = crate::issue::parse_key(key).map(|(_, _, ids)| ids).unwrap_or_default();
        ids.iter().any(|id| was.contains(id) && !is.contains(id)) && !ids.iter().any(|id| exists(*id))
    };
    let n = prj.check_settings.accepted.len();
    prj.check_settings.accepted.retain(|a| !gone(&a.id));
    n - prj.check_settings.accepted.len()
}

#[cfg(test)]
mod tests;
