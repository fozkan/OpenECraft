//! The configurations of the project in the configurator pane (roadmap 2.24): a macro with components, its parameters as
//! fields, its components with a switch for each, and what a run would do. The tree and the plan are kept between the
//! frames; a plan is made when it is asked for and after a change made here, never by drawing alone.

use crate::app::{edit_step, macro_values_ui};
use crate::session::Session;
use egui::RichText;
use openecraft_api::Plugins;
use openecraft_core::config::instances::{self as pages, convert, Made, Object, Pages, Run};
use openecraft_core::macro_class::components::{Node, State as NodeState};
use openecraft_core::macro_class::instances::{self, Given};
use openecraft_core::macros::{self, MacroLibrary};
use openecraft_core::model::config::{ConfigInstance, Pin};
use openecraft_core::model::{Page, Project};
use openecraft_i18n::{tr, tr_fmt, Lang};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::{style, ui_kit};
use std::collections::BTreeSet;

/// A click of the card: one undo step each.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Create { name: String, macro_name: String },
    Values(u64, Given),
    /// The switch of the component of this path; none: its rule decides again.
    Pin(u64, String, Option<Pin>),
    Generate(u64),
    /// A run that gives this the generated state, whatever was changed there by hand.
    Replace(u64, Object),
    /// This is the user's from now on.
    Detach(Object),
    /// With what becomes of its pages.
    Delete(u64, Pages),
    /// The options and rules become a configuration.
    Convert,
}

/// What the card asks for.
#[derive(Default)]
pub struct Asked {
    /// The values of a field that was left: by a click on a button this comes with `act` and is to run before it.
    pub values: Option<Act>,
    pub act: Option<Act>,
    /// A page (id) to show, with an item on it (0: none).
    pub goto: Option<(u64, u64)>,
}

/// The project window, the state of its project, the configuration, the pages others hold and the language something was made of.
#[derive(Clone, PartialEq)]
struct Of {
    window: u32,
    generation: u64,
    id: u64,
    held: BTreeSet<u64>,
    lang: Lang,
}

#[derive(Default)]
pub struct State {
    /// The configuration shown.
    selected: u64,
    name: String,
    macro_name: String,
    tree: Option<(Of, Result<Vec<Node>, String>)>,
    plan: Option<(Of, Result<Run, String>)>,
    /// The plan is to be made with the next frame.
    wanted: bool,
}

/// The macros a configuration can be made of: those with components of the standards, of the library and of the project.
fn classes<'a>(prj: &'a Project, lib: &'a MacroLibrary) -> Vec<&'a str> {
    macros::available(prj, lib).into_iter().filter(|m| !m.components.is_empty()).map(|m| m.name.as_str()).collect()
}

/// `name`, with a number if a configuration has it.
fn free_name(prj: &Project, name: &str) -> String {
    let free = |name: &String| prj.configuration.instances.iter().all(|i| i.name != *name);
    std::iter::once(name.to_string()).chain((2..).map(|n| format!("{name} {n}"))).find(free).unwrap_or_default()
}

/// The card with the configurations of the project of `window`; `held` are the pages other users have locked.
pub fn configurations_card(ui: &mut egui::Ui, session: &Session, lib: &MacroLibrary, st: &mut State, window: u32, held: &BTreeSet<u64>) -> Asked {
    let mut asked = Asked::default();
    ui_kit::card(ui, |ui| {
        ui_kit::card_header(ui, tr("Configurations"));
        new_row(ui, &session.prj, lib, st, &mut asked);
        let list = &session.prj.configuration.instances;
        let Some(i) = list.iter().find(|i| i.id == st.selected).or(list.first()) else { return };
        st.selected = i.id;
        ui.horizontal_wrapped(|ui| {
            for other in list {
                if ui.selectable_label(other.id == i.id, &other.name).clicked() {
                    st.selected = other.id;
                }
            }
        });
        ui_kit::hairline(ui);
        let of = Of { window, generation: session.prj.generation(), id: i.id, held: held.clone(), lang: openecraft_i18n::lang() };
        shown(ui, session, i, st, of, &mut asked);
    });
    asked
}

fn new_row(ui: &mut egui::Ui, prj: &Project, lib: &MacroLibrary, st: &mut State, asked: &mut Asked) {
    let classes = classes(prj, lib);
    let Some(first) = classes.first() else {
        ui.weak(tr("A configuration makes pages from a macro with components, e.g. a pump station with a page for each pump. Neither the macro library nor the project has such a macro."));
        return;
    };
    if !classes.contains(&st.macro_name.as_str()) {
        st.macro_name = first.to_string();
    }
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("cfg_new_macro").selected_text(st.macro_name.clone()).show_ui(ui, |ui| {
            for name in &classes {
                ui.selectable_value(&mut st.macro_name, name.to_string(), *name);
            }
        });
        let default = free_name(prj, &st.macro_name);
        ui.add(egui::TextEdit::singleline(&mut st.name).hint_text(&default).desired_width(160.0));
        if icons::text_button(ui, Icon::Plus, tr("New configuration")).clicked() {
            let name = if st.name.trim().is_empty() { default } else { st.name.trim().to_string() };
            asked.act = Some(Act::Create { name, macro_name: st.macro_name.clone() });
        }
    });
}

/// The configuration `i`: its values, its components, its plan.
fn shown(ui: &mut egui::Ui, session: &Session, i: &ConfigInstance, st: &mut State, of: Of, asked: &mut Asked) {
    let prj: &Project = &session.prj;
    // While something is typed or dragged the tree waits.
    let made = st.tree.as_ref().is_some_and(|(x, _)| *x == of || (session.has_open_ops() && (x.window, x.id) == (of.window, of.id)));
    if !made {
        st.tree = Some((of.clone(), instances::tree(prj, i)));
    }
    if st.wanted && !session.has_open_ops() {
        st.wanted = false;
        st.plan = Some((of.clone(), pages::plan(prj, i.id, &of.held, &BTreeSet::new())));
    }
    if let Some(m) = macros::of_project(prj, &i.macro_name) {
        if let Some(values) = macro_values_ui::value_rows(ui, i.id, m, &i.values) {
            asked.values = Some(Act::Values(i.id, values));
        }
    }
    ui.add_space(6.0);
    match &st.tree {
        Some((_, Ok(tree))) => tree_rows(ui, i, tree, asked),
        Some((_, Err(e))) => _ = ui.colored_label(style::error(), e),
        None => {}
    }
    ui.add_space(6.0);
    let plan = st.plan.as_ref().filter(|(x, _)| (x.window, x.id) == (of.window, of.id));
    ui.horizontal_wrapped(|ui| {
        if icons::text_button(ui, Icon::Settings, tr("Generate")).on_hover_text(tr("Makes the pages follow the configuration, as one undo step. What you changed by hand stays")).clicked() {
            asked.act = Some(Act::Generate(i.id));
        }
        if icons::text_button(ui, Icon::Find, tr("Show plan")).on_hover_text(tr("Lists what Generate would do; nothing is changed")).clicked() {
            st.wanted = true;
        }
        delete_button(ui, i.id, asked);
    });
    match plan {
        Some((x, _)) if *x != of => _ = ui.weak(tr("The project has changed since this plan was made")),
        _ => {}
    }
    match plan {
        Some((_, Ok(run))) => plan_rows(ui, i.id, run, asked),
        Some((_, Err(e))) => _ = ui.colored_label(style::error(), e),
        None => {}
    }
}

fn delete_button(ui: &mut egui::Ui, id: u64, asked: &mut Asked) {
    ui.menu_button(tr("Delete the configuration"), |ui| {
        for (text, choice) in [(tr("Keep its pages"), Pages::Keep), (tr("Delete its pages too"), Pages::Delete)] {
            if ui.button(text).clicked() {
                asked.act = Some(Act::Delete(id, choice));
                ui.close();
            }
        }
    });
}

fn tree_rows(ui: &mut egui::Ui, i: &ConfigInstance, tree: &[Node], asked: &mut Asked) {
    let gone = instances::gone_pins(tree, i);
    let mut unpin = |ui: &mut egui::Ui, path: &str| {
        if icons::button(ui, Icon::Undo, tr("Its rule decides again")).clicked() {
            asked.act = Some(Act::Pin(i.id, path.into(), None));
        }
    };
    let mut switch = None;
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().id_salt("cfg_tree").max_height(260.0).auto_shrink([false, true]).show_rows(ui, height, tree.len() + gone.len(), |ui, rows| {
        for row in rows {
            ui.horizontal(|ui| {
                let Some(n) = tree.get(row) else {
                    let path = gone[row - tree.len()];
                    ui.label(path);
                    ui.weak(tr("This component is not there any more"));
                    unpin(ui, path);
                    return;
                };
                let depth = if n.path.is_empty() { 0 } else { 1 + n.path.matches('/').count() };
                ui.add_space(depth as f32 * 16.0);
                let detached = n.pin == Some(Pin::Detached);
                let mut on = n.state != NodeState::Off;
                if ui.add_enabled(!detached, egui::Checkbox::without_text(&mut on)).changed() {
                    switch = Some(Act::Pin(i.id, n.path.clone(), Some(if on { Pin::On } else { Pin::Off })));
                }
                match n.path.rsplit('/').next().filter(|key| !key.is_empty()) {
                    Some(key) => {
                        ui.label(key);
                        ui.weak(&n.macro_name);
                    }
                    None => _ = ui.label(&n.macro_name),
                }
                if detached {
                    ui.weak(tr("Its page is yours"));
                }
                if n.pin.is_some() {
                    unpin(ui, &n.path);
                }
                if let NodeState::Failed(e) = &n.state {
                    ui.colored_label(style::error(), e);
                }
            });
        }
    });
    if switch.is_some() {
        asked.act = switch;
    }
}

/// The pages of `made` by the path of their component.
fn listed(made: &[Made]) -> String {
    made.iter().map(|m| if m.path.is_empty() { m.page.clone() } else { format!("{} ({})", m.path, m.page) }).collect::<Vec<_>>().join(", ")
}

fn plan_rows(ui: &mut egui::Ui, id: u64, run: &Run, asked: &mut Asked) {
    if *run == Run::default() {
        ui.colored_label(style::ok(), tr("The pages fit the configuration: there is nothing to do"));
        return;
    }
    if !run.inserted.is_empty() {
        ui.label(tr_fmt!("Pages to insert: {}", listed(&run.inserted)));
    }
    if !run.changed.is_empty() {
        ui.label(tr_fmt!("Pages to change: {}", listed(&run.changed)));
    }
    if !run.deleted.is_empty() {
        ui.label(tr_fmt!("Pages to delete: {}", listed(&run.deleted)));
    }
    if !run.kept_devices.is_empty() {
        ui.label(tr_fmt!("Devices that stay, as their data was changed by hand: {}", run.kept_devices.join(", ")));
    }
    for (path, e) in &run.errors {
        ui.colored_label(style::error(), format!("{path}: {e}"));
    }
    if run.conflicts.is_empty() && run.edits.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.label(RichText::new(tr("What stays as it is")).strong());
    let pages = run.conflicts.iter().map(|(made, reason)| (made, None, None, "", reason.as_str()));
    let edits = run.edits.iter().map(|e| (&e.made, Some(e.child.clone()), e.item, e.name.as_str(), e.reason()));
    for (made, child, item, name, reason) in pages.chain(edits) {
        let object = Object { page: made.id, child };
        ui.horizontal_wrapped(|ui| {
            if ui.link(listed(std::slice::from_ref(made))).on_hover_text(tr("Show it on its page")).clicked() {
                asked.goto = Some((made.id, item.unwrap_or_default()));
            }
            if !name.is_empty() {
                ui.label(RichText::new(name).strong());
            }
            ui.colored_label(style::warning(), reason);
            if ui.button(tr("Replace")).on_hover_text(tr("Generates, and writes over what was changed here by hand")).clicked() {
                asked.act = Some(Act::Replace(id, object.clone()));
            }
            if ui.button(tr("Make it mine")).on_hover_text(tr("It is no longer generated: no run lists, changes or draws it again")).clicked() {
                asked.act = Some(Act::Detach(object));
            }
        });
    }
}

/// Runs `act` as one undo step, after an edit still open, and gives what there is to tell. The pages `held` by other
/// users stay as they are. When it is refused nothing changes.
pub fn configuration_step(session: &mut Session, plugins: &Plugins, lib: &MacroLibrary, held: &BTreeSet<u64>, st: &mut State, act: Act) -> Result<Option<String>, String> {
    if plugins.command("generate_configuration").is_none() {
        return Err(tr_fmt!("The plugin {} is switched off", tr("Configurator")));
    }
    let free = |prj: &Project, of: &dyn Fn(&Page) -> bool| {
        if prj.pages.iter().any(|p| held.contains(&p.id) && of(p)) { Err(tr("Another user has locked the page").to_string()) } else { Ok(()) }
    };
    let told = match act {
        Act::Create { name, macro_name } => {
            st.selected = edit_step(session, "create_config_instance", |prj| instances::create(prj, lib, &name, &macro_name))?;
            st.name.clear();
            None
        }
        Act::Values(id, values) => {
            edit_step(session, "set_config_values", |prj| instances::set_values(prj, id, &values, &Given::new()))?;
            None
        }
        Act::Pin(id, path, pin) => {
            edit_step(session, "pin_component", |prj| instances::pin(prj, id, &path, pin))?;
            None
        }
        Act::Generate(id) => Some(run_text(&edit_step(session, "generate_configuration", |prj| pages::generate_except(prj, id, held))?)),
        Act::Replace(id, object) => {
            let run = edit_step(session, "generate_configuration", |prj| pages::generate_replacing(prj, id, held, &[object.clone()].into()))?;
            let mut text = run_text(&run);
            let page = run.conflicts.iter().find(|(made, _)| made.id == object.page).map(|(_, reason)| reason.as_str());
            let refused = page.or_else(|| run.edits.iter().find(|e| e.made.id == object.page && Some(&e.child) == object.child.as_ref()).map(|e| e.reason()));
            if let Some(reason) = refused {
                text = format!("{text}\n{}", tr_fmt!("Not replaced: {}", reason));
            }
            let was = |r: &pages::Replaced| format!("{} {}", r.name, r.was.values().filter(|v| !v.is_empty()).map(|v| format!("\"{v}\"")).collect::<Vec<_>>().join(", ")).trim().to_string();
            if !run.replaced.is_empty() {
                text = format!("{text}\n{}", tr_fmt!("Written over: {}", run.replaced.iter().map(was).collect::<Vec<_>>().join("; ")));
            }
            Some(text)
        }
        Act::Detach(object) => {
            edit_step(session, "detach_generated", |prj| pages::detach(prj, &[object].into(), held))?;
            None
        }
        Act::Delete(id, choice) => {
            edit_step(session, "delete_config_instance", |prj| {
                free(prj, &|p| p.component_of(id).is_some())?;
                pages::delete(prj, id, Some(choice))
            })?;
            None
        }
        Act::Convert => {
            let done = edit_step(session, "convert_configurator", |prj| {
                free(prj, &Page::is_of_rules)?;
                convert::convert(prj, lib, None)
            })?;
            st.selected = done.instance;
            let mut text = tr("The options and rules are a configuration now").to_string();
            if !done.renamed.is_empty() {
                let names: Vec<String> = done.renamed.iter().map(|(option, parameter)| format!("{option} = {parameter}")).collect();
                text = format!("{text}\n{}", tr_fmt!("Options with new names: {}", names.join(", ")));
            }
            Some(text)
        }
    };
    st.wanted = true;
    Ok(told)
}

fn run_text(run: &Run) -> String {
    let stays: BTreeSet<u64> = run.conflicts.iter().map(|(made, _)| made.id).collect();
    tr_fmt!("Pages: {} inserted, {} changed, {} deleted, {} left as they are", run.inserted.len(), run.changed.len(), run.deleted.len(), stays.len())
}
