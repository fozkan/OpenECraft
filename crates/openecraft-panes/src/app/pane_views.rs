//! The view each navigator pane draws (roadmap 2.41 PR 10, `docs/roadmap/plans/2-41-views.md`): a
//! pane shows its shipped view until the user chooses another one of the same kind of object, from
//! the plugins or the project. The choice belongs to the user ([`super::ShellState`]), not to the
//! project: in a project without the view chosen the pane shows its shipped one.

use crate::dock::LeftTab;
use crate::session::Session;
use openecraft_api::params::text;
use openecraft_api::Plugins;
use openecraft_core::forms::{LevelKey, ReportColumn, ReportRoot, ViewDef};
use openecraft_core::model::Project;
use openecraft_i18n::tr_fmt;
use openecraft_view::TreeNode;
use std::collections::BTreeMap;

/// The kinds of objects the panes list, each with the shipped view shown until another is chosen.
const SHIPPED: [(LeftTab, ReportRoot, &str); 11] = [
    (LeftTab::Pages, ReportRoot::Page, "pages"),
    (LeftTab::Devices, ReportRoot::Device, "devices_by_structure"),
    (LeftTab::Connections, ReportRoot::WireUnit, "connections"),
    (LeftTab::Cables, ReportRoot::Cable, "cables"),
    (LeftTab::Check, ReportRoot::Issue, "messages"),
    (LeftTab::Review, ReportRoot::Comment, "comments"),
    (LeftTab::Plc, ReportRoot::PlcPoint, "plc"),
    (LeftTab::Strips, ReportRoot::StripTerminal, "terminal_strips"),
    (LeftTab::Strips, ReportRoot::PlugContact, "plugs"),
    (LeftTab::Strips, ReportRoot::PlugSide, "plug_sides"),
    (LeftTab::Unplaced, ReportRoot::Unplaced, "unplaced"),
];

/// The kinds of objects a navigator pane lists; none for a pane that draws no view (the layers).
pub fn roots(tab: LeftTab) -> impl Iterator<Item = ReportRoot> {
    SHIPPED.into_iter().filter(move |s| s.0 == tab).map(|s| s.1)
}

/// The views chosen, by the name of the shipped view they stand in for.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct PaneViews(BTreeMap<String, String>);

impl PaneViews {
    fn shipped(root: &ReportRoot) -> &'static str {
        SHIPPED.iter().find(|s| s.1 == *root).map_or("", |s| s.2)
    }

    /// The view the pane of `root` draws: the one chosen while the plugins or the project have it,
    /// else the shipped one. With the plugin of the shipped views switched off a definition without
    /// levels, which [`Session::view`] refuses by its name.
    pub fn shown(&self, plugins: &Plugins, prj: &Project, root: ReportRoot) -> ViewDef {
        let shipped = Self::shipped(&root);
        let find = |name: &str| plugins.view_of(prj, name).filter(|v| v.root == root);
        self.0.get(shipped).and_then(|name| find(name)).or_else(|| find(shipped)).unwrap_or_else(|| ViewDef { name: shipped.into(), root, ..Default::default() })
    }

    pub fn choose(&mut self, root: &ReportRoot, name: &str) {
        let shipped = Self::shipped(root);
        if name == shipped {
            self.0.remove(shipped);
        } else {
            self.0.insert(shipped.into(), name.into());
        }
    }
}

/// The views of `root` a pane offers: the shipped ones, those of plugins, those of the project.
pub fn offered(plugins: &Plugins, prj: &Project, root: &ReportRoot) -> Vec<ViewDef> {
    plugins.views_of(prj).into_iter().filter(|v| v.root == *root).collect()
}

/// The title of a view as shown.
pub fn title(def: &ViewDef) -> String {
    if def.title.is_empty() { def.name.clone() } else { text(&def.title).to_string() }
}

/// Copies a view into the project under a free name, one undo step; gives the name.
pub fn copy_to_project(session: &mut Session, plugins: &Plugins, def: &ViewDef) -> Result<String, String> {
    let base = format!("{}_copy", def.name);
    let names = std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}_{n}")));
    let name = names.into_iter().find(|n| plugins.view_of(&session.prj, n).is_none()).unwrap_or(base);
    let copy = ViewDef { name: name.clone(), title: tr_fmt!("{} (copy)", title(def)).to_string().into(), ..def.clone() };
    // Not by the command `define_view`, which runs a view once before it stores it: seconds in a large
    // project, for a view that ran already.
    super::edit_copy(session, "define_view", |prj| {
        prj.forms.view_defs.push(copy);
        Ok(())
    })?;
    Ok(name)
}

/// Gives a view other columns, one undo step: a view of the project keeps them, the program's or a plugin's stays
/// as it is and a copy in the project gets them, as a working section does. Gives the name of the view with them.
pub fn set_columns(session: &mut Session, plugins: &Plugins, def: &ViewDef, columns: Vec<ReportColumn>) -> Result<String, String> {
    let Some(at) = session.prj.forms.view_defs.iter().position(|d| d.name == def.name && !d.working_section) else {
        return copy_to_project(session, plugins, &ViewDef { columns, working_section: false, ..def.clone() });
    };
    super::edit_copy(session, "define_view", |prj| {
        prj.forms.view_defs[at].columns = columns;
        Ok(())
    })?;
    Ok(def.name.clone())
}

/// The text of the filter box for the first input of a view; none for a view without inputs.
pub fn inputs(def: &ViewDef, filter: &str) -> BTreeMap<String, String> {
    def.inputs.first().map(|i| (i.name.clone(), filter.to_string())).into_iter().collect()
}

/// Whether the filter box is of use: not for a view without inputs. `def` has no name before the
/// pane asked for its view.
pub fn takes_filter(def: &ViewDef) -> bool {
    def.name.is_empty() || !def.inputs.is_empty()
}

/// The rows of a view by group, for a pane that draws a list below each heading: the titles of a
/// group and those above it, empty for the rows in none. A level by one of the formats `own` gives
/// no heading: the pane groups its rows by that itself.
pub fn groups(def: &ViewDef, tree: &TreeNode, own: &[&str]) -> Vec<(String, Vec<usize>)> {
    fn walk(def: &ViewDef, node: &TreeNode, own: &[&str], heading: &str, out: &mut Vec<(String, Vec<usize>)>) {
        match out.last_mut() {
            _ if node.rows.is_empty() => {}
            Some((h, rows)) if h == heading => rows.extend(&node.rows),
            _ => out.push((heading.to_string(), node.rows.clone())),
        }
        for c in &node.children {
            let level = c.level().and_then(|l| def.levels.get(l));
            let heading = match level.map(|l| &l.by) {
                Some(LevelKey::Format(f)) if own.contains(&f.trim()) => heading.to_string(),
                _ if heading.is_empty() => c.title.clone(),
                _ => format!("{heading} › {}", c.title),
            };
            walk(def, c, own, &heading, out);
        }
    }
    let mut out = Vec::new();
    walk(def, tree, own, "", &mut out);
    // The rows of the levels the pane groups by itself, in the order of the view.
    out.iter_mut().for_each(|g| g.1.sort_unstable());
    out
}

/// Draws the group `n` of a pane: `body` below its heading, alone without one.
pub fn headed(ui: &mut egui::Ui, n: usize, heading: &str, body: impl FnOnce(&mut egui::Ui)) {
    if heading.is_empty() {
        return body(ui);
    }
    openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(egui::RichText::new(heading).strong()).default_open(true), ("view_group", n, heading), body);
}

#[cfg(test)]
mod tests;
