//! The Connections pane (roadmap 2.41 PR 5, `docs/roadmap/plans/2-41-views.md`): the numbering
//! units of the view chosen ([`PaneViews`]), from [`Session::view`], which builds them once per
//! analysis. The view is asked again only when the analysis or the filter changed
//! ([`ConnectionsPane::update`]), so an idle frame evaluates no row; only the lines on screen are
//! drawn.

use super::pane_views::{self, PaneViews};
use super::*;
use openecraft_api::Plugins;
use openecraft_core::conndef::Change;
use openecraft_core::model::ConnDef;
use openecraft_i18n::tr_const;
use std::collections::BTreeSet;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_view::{ViewParams, WireUnit};

const PLACE_HINT: &str = tr_const!("Click on the wire in the drawing: a connection definition point there gives its connection what is set on this one. Several go one after the other, or a drag across the wires takes them in order. An unplaced connection is drawn then.");

/// A line of the pane.
enum Line {
    /// The heading of a group of the view.
    Group(String),
    Unit(Box<WireUnit>),
}

/// What the lines were made for.
#[derive(Clone, Debug, PartialEq)]
struct Stamp {
    analysis: u64,
    filter: String,
}

/// The Connections pane: the filter and the numbering units it keeps.
#[derive(Default)]
pub struct ConnectionsPane {
    pub filter: String,
    /// The view last asked for.
    def: ViewDef,
    /// Drawn since the last [`ConnectionsPane::update`]: a hidden pane asks for nothing.
    shown: bool,
    /// The connections chosen, by the first wire of each: the values below change all of them.
    pub chosen: BTreeSet<u64>,
    /// The two connection points of a new unplaced connection as typed.
    ends: [String; 2],
    /// The one clicked last: Shift chooses up to it.
    anchor: Option<u64>,
    /// The values as typed, with the connections and the analysis they were made for.
    typed: Option<(BTreeSet<u64>, u64, Typed)>,
    /// Their description, for the same.
    described: Option<(BTreeSet<u64>, u64, [Option<String>; 2])>,
    /// What the view was last asked for, also when it could not be had: the error holds until
    /// something changes.
    asked: Option<Stamp>,
    /// The number changed last by hand here, old and new, and for which analysis how many connections still have the old one.
    renamed: Option<(String, String)>,
    still: Option<(u64, usize)>,
    kept: Option<Vec<Line>>,
    error: Option<String>,
}

/// What the pane does with unplaced connections.
#[derive(Clone, Debug, PartialEq)]
pub enum PlanStep {
    /// A new one between two connection points, by their designations.
    Add(String, String),
    /// The one of this definition point deleted.
    Delete(u64),
    /// The drawing of the connection of this wire deleted.
    Unplace(u64),
}

/// The values of the connections chosen as the fields show them: empty where they differ.
#[derive(Clone, Debug, Default, PartialEq)]
struct Typed {
    number: String,
    color: String,
    cross_section: String,
    class: String,
    description: String,
    group: String,
}

/// The description and the grouping the definition points of the connections chosen give (none: they differ).
fn said_of(session: &Session, units: &[&WireUnit]) -> [Option<String>; 2] {
    let plans: std::collections::HashMap<u64, &ConnDef> = session.prj.pages.iter().flat_map(|p| &p.conn_defs).filter(|c| c.planned().is_some()).map(|c| (c.id, c)).collect();
    let index = openecraft_core::model::connection::Index::new(&session.prj, units.iter().filter(|u| u.plan == 0).flat_map(|u| &u.wires).map(|w| w.0).collect::<BTreeSet<_>>());
    let of = |u: &WireUnit| {
        if let Some(c) = plans.get(&u.plan) {
            return [c.description.clone(), c.group.clone()];
        }
        let net = openecraft_core::netlist::Net { wires: u.wires.clone(), ..Default::default() };
        let points = openecraft_core::wirenum::points_in(&session.prj, &index, &net);
        let first = |f: fn(&ConnDef) -> &String| points.iter().map(|c| f(c)).find(|v| !v.is_empty()).cloned().unwrap_or_default();
        [first(|c| &c.description), first(|c| &c.group)]
    };
    let all: Vec<[String; 2]> = units.iter().map(|u| of(u)).collect();
    [0, 1].map(|i| all.first().map(|a| a[i].clone()).filter(|v| all.iter().all(|a| a[i] == *v)))
}

impl Typed {
    fn of(units: &[&WireUnit]) -> Typed {
        let common = |f: fn(&WireUnit) -> &String| {
            let first = units.first().map(|u| f(u).clone()).unwrap_or_default();
            if units.iter().all(|u| *f(u) == first) { first } else { String::new() }
        };
        Typed { number: common(|u| &u.number), color: common(|u| &u.color), cross_section: common(|u| &u.cross_section), class: common(|u| &u.class), ..Default::default() }
    }
}

/// What a click in the pane asks for.
#[derive(Default)]
pub struct ConnectionsOut {
    /// A wire: the page and its id.
    pub jump: Option<(usize, u64)>,
    /// The wires of a unit, to select those on the page shown.
    pub select: Option<Vec<(usize, u64)>>,
    /// The wire in whose middle a connection definition point is placed.
    pub define: Option<(usize, u64)>,
    /// The connections whose data the next clicks on wires place, by [`WireUnit::id`].
    pub place: Option<Vec<u64>>,
    /// An unplaced connection made or deleted, or a drawing taken away.
    pub plan: Option<PlanStep>,
    /// New values for the connections of these wires.
    pub change: Option<(Vec<u64>, Change)>,
    /// The connections that still have the first number take the second.
    pub carry: Option<(String, String)>,
}

impl ConnectionsPane {
    fn stamp(&self, session: &Session) -> Stamp {
        Stamp { analysis: session.analysis.id, filter: self.filter.clone() }
    }

    /// Whether the units are those of the analysis and the filter of the moment.
    pub fn is_current(&self, session: &Session) -> bool {
        self.asked.as_ref().is_some_and(|s| *s == self.stamp(session))
    }

    /// The units shown, in their order.
    pub fn units(&self) -> impl Iterator<Item = &WireUnit> {
        self.kept.iter().flatten().filter_map(|l| if let Line::Unit(u) = l { Some(&**u) } else { None })
    }

    /// Brings the units up to date, if the pane was drawn since the last call; before the panes
    /// are drawn, while the index is in the session.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins, views: &PaneViews) {
        if !std::mem::take(&mut self.shown) {
            return;
        }
        let def = views.shown(plugins, &session.prj, ReportRoot::WireUnit);
        if self.def == def && self.is_current(session) {
            return;
        }
        self.def = def;
        self.asked = Some(self.stamp(session));
        let params = ViewParams { inputs: pane_views::inputs(&self.def, &self.filter), ..Default::default() };
        match session.view(plugins, &self.def.name, &params) {
            Ok((tree, rows)) => {
                let mut lines = Vec::new();
                for (heading, at) in pane_views::groups(&self.def, &tree, &[]) {
                    lines.extend((!heading.is_empty()).then_some(Line::Group(heading)));
                    lines.extend(at.into_iter().filter_map(|i| rows.rows[i].unit().cloned().map(|u| Line::Unit(Box::new(u)))));
                }
                self.kept = Some(lines);
                self.error = rows.error.clone();
            }
            Err(e) => {
                self.kept = None;
                self.error = Some(e);
            }
        }
    }

    /// The filter and the lines on screen; `can_define`: the command that places a connection
    /// definition point is there.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, can_define: bool) -> ConnectionsOut {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            let w = ui.available_width().max(80.0);
            ui.add_enabled(pane_views::takes_filter(&self.def), egui::TextEdit::singleline(&mut self.filter).hint_text(tr("Filter connections…")).desired_width(w));
        });
        self.shown = true;
        if !self.is_current(session) {
            // The units follow in the next frame (`update`).
            ui.ctx().request_repaint();
        }
        let mut out = ConnectionsOut::default();
        if let Some(e) = &self.error {
            ui.label(e.as_str());
        }
        ui.weak(tr_fmt!("{} connections", self.units().count()));
        ui.collapsing(tr("New unplaced connection"), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (end, hint) in self.ends.iter_mut().zip([tr("From, e.g. -K1:A1"), tr("To, e.g. -X1:3")]) {
                    ui.add(egui::TextEdit::singleline(end).hint_text(hint).desired_width(110.0));
                }
                let [from, to] = self.ends.each_ref().map(|e| e.trim().to_string());
                if ui.add_enabled(!from.is_empty() && !to.is_empty(), egui::Button::new(tr("Create"))).clicked() {
                    out.plan = Some(PlanStep::Add(from, to));
                }
            });
        });
        self.values(ui, session, can_define, &mut out);
        self.carry_over(ui, session, &mut out);
        let lines = self.kept.as_deref().unwrap_or(&[]);
        let mut clicked = None;
        let row_h = ui.spacing().interact_size.y.max(20.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_h, lines.len(), |ui, range| {
            for line in &lines[range] {
                let unit = match line {
                    Line::Unit(unit) => unit,
                    Line::Group(title) => {
                        ui.add_sized([ui.available_width(), row_h], egui::Label::new(RichText::new(title).strong()).truncate().halign(egui::Align::Min));
                        continue;
                    }
                };
                let first = unit.wires[0];
                let title = RichText::new(unit.title()).monospace();
                let title = if unit.plan == 0 { title } else { title.italics().weak() };
                let r = ui.add(egui::Button::selectable(self.chosen.contains(&unit.id()), title).truncate());
                let details = [&unit.potential, &unit.color, &unit.cross_section, &unit.class, &unit.cable].into_iter().filter(|v| !v.is_empty()).map(String::as_str).collect::<Vec<_>>().join(" · ");
                let details = if unit.plan == 0 { details } else { format!("{}\n{details}", tr("Unplaced: not drawn yet")).trim_end().to_string() };
                let r = if details.is_empty() { r } else { r.on_hover_text(details) };
                if r.clicked() {
                    clicked = Some((unit.id(), ui.input(|i| i.modifiers)));
                    if clicked.is_some_and(|(_, m)| !m.command && !m.shift) {
                        out.jump = Some(first);
                    }
                }
                r.context_menu(|ui| {
                    if ui.button(tr("Show")).clicked() {
                        out.jump = Some(first);
                    }
                    if ui.add_enabled(can_define, egui::Button::new(tr("Place on a wire"))).on_hover_text(tr(PLACE_HINT)).on_disabled_hover_text(tr("The plugin of this command is switched off")).clicked() {
                        out.place = Some(vec![unit.id()]);
                    }
                    if unit.plan != 0 {
                        if ui.button(tr("Delete unplaced connection")).clicked() {
                            out.plan = Some(PlanStep::Delete(unit.plan));
                        }
                        return;
                    }
                    if ui.button(tr("Delete placement")).on_hover_text(tr("The wires go; the connection stays unplaced with its values")).clicked() {
                        out.plan = Some(PlanStep::Unplace(first.1));
                    }
                    if ui.button(tr("Select wires on this page")).clicked() {
                        out.select = Some(unit.wires.clone());
                    }
                    if ui.add_enabled(can_define, egui::Button::new(tr("Place connection definition point"))).on_hover_text(tr("In the middle of the first wire")).on_disabled_hover_text(tr("The plugin of this command is switched off")).clicked() {
                        out.define = Some(first);
                    }
                });
            }
        });
        if let Some((wire, m)) = clicked {
            self.choose(wire, m);
        }
        out
    }

    /// After a number changed here: the offer to give it to the other connections that still have the old one.
    fn carry_over(&mut self, ui: &mut egui::Ui, session: &Session, out: &mut ConnectionsOut) {
        let Some((from, to)) = &self.renamed else { return };
        // Not in the frame of the change: the project has it in the next one.
        if out.change.is_some() {
            return;
        }
        let n = self.still.filter(|s| s.0 == session.analysis.id).map_or_else(|| still_numbered(session, from, to), |s| s.1);
        self.still = Some((session.analysis.id, n));
        if n == 0 {
            return;
        }
        let mut done = false;
        openecraft_ui::ui_kit::card(ui, |ui| {
            ui.label(super::counted(n, &tr_fmt!("1 other connection still has the wire number {}", from), tr_fmt!("{} other connections still have the wire number {}", n, from)));
            ui.horizontal(|ui| {
                if ui.button(tr_fmt!("Change to {}", to)).clicked() {
                    out.carry = Some((from.clone(), to.clone()));
                    done = true;
                }
                done |= ui.button(tr("Keep")).clicked();
            });
        });
        ui.add_space(6.0);
        if done {
            self.renamed = None;
        }
    }

    /// A click on the connection of `wire`: it alone, with Ctrl added or taken away, with Shift
    /// all from the one clicked before.
    fn choose(&mut self, wire: u64, m: egui::Modifiers) {
        let shown: Vec<u64> = self.units().map(|u| u.id()).collect();
        let at = |w: u64| shown.iter().position(|x| *x == w);
        match (at(wire), self.anchor.and_then(at)) {
            (Some(to), Some(from)) if m.shift => {
                self.chosen = shown[from.min(to)..=from.max(to)].iter().copied().collect();
                return;
            }
            _ if m.command => {
                if !self.chosen.remove(&wire) {
                    self.chosen.insert(wire);
                }
            }
            _ => self.chosen = BTreeSet::from([wire]),
        }
        self.anchor = Some(wire);
    }

    /// The values of the connections chosen; one changed goes to all of them when its field is left.
    fn values(&mut self, ui: &mut egui::Ui, session: &Session, can_define: bool, out: &mut ConnectionsOut) {
        // Those the filter or an edit took away are not changed unseen.
        let units: Vec<&WireUnit> = self.kept.iter().flatten().filter_map(|l| if let Line::Unit(u) = l { Some(&**u) } else { None }).filter(|u| self.chosen.contains(&u.id())).collect();
        if units.is_empty() {
            return;
        }
        let wires: Vec<u64> = units.iter().map(|u| u.id()).collect();
        let stamp: BTreeSet<u64> = wires.iter().copied().collect();
        let described = self.described.take().filter(|d| d.0 == stamp && d.1 == session.analysis.id).map_or_else(|| said_of(session, &units), |d| d.2);
        let was = Typed { description: described[0].clone().unwrap_or_default(), group: described[1].clone().unwrap_or_default(), ..Typed::of(&units) };
        let mut typed = self.typed.take().filter(|t| t.0 == stamp && t.1 == session.analysis.id).map_or_else(|| was.clone(), |t| t.2);
        let mut change = Change::default();
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, &super::counted(units.len(), tr("1 connection"), tr_fmt!("{} connections", units.len())));
            let hint = |f: fn(&WireUnit) -> &String| if units.iter().any(|u| f(u) != f(units[0])) { tr("(several)") } else { "" };
            egui::Grid::new("connection_values").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                let field = |ui: &mut egui::Ui, title: &str, text: &mut String, was: &str, hint: &str| {
                    ui.label(title);
                    let r = ui.add(egui::TextEdit::singleline(text).hint_text(hint).desired_width(110.0));
                    ui.end_row();
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        *text = was.to_string();
                    }
                    (r.lost_focus() && text.trim() != was).then(|| text.trim().to_string())
                };
                if units.len() == 1 {
                    change.number = field(ui, tr("Wire number"), &mut typed.number, &was.number, tr("not numbered"));
                }
                change.color = field(ui, tr("Colour"), &mut typed.color, &was.color, hint(|u| &u.color));
                change.cross_section = field(ui, tr("Cross-section"), &mut typed.cross_section, &was.cross_section, hint(|u| &u.cross_section));
                let differs = hint(|u| &u.class);
                let mut class = if typed.class.is_empty() { differs.to_string() } else { typed.class.clone() };
                let shown = class.clone();
                super::potentials_ui::class_field(ui, &mut class, &session.prj.connection_classes);
                change.class = (class != shown).then_some(class);
                change.description = field(ui, tr("Description"), &mut typed.description, &was.description, if described[0].is_none() { tr("(several)") } else { "" });
                change.group = field(ui, tr("Grouping"), &mut typed.group, &was.group, if described[1].is_none() { tr("(several)") } else { "" });
            });
            if ui.add_enabled(can_define, egui::Button::new(tr("Place on a wire"))).on_hover_text(tr(PLACE_HINT)).on_disabled_hover_text(tr("The plugin of this command is switched off")).clicked() {
                out.place = Some(wires.clone());
            }
        });
        self.described = Some((stamp.clone(), session.analysis.id, described));
        if change.is_empty() {
            self.typed = Some((stamp, session.analysis.id, typed));
        } else {
            if let Some(number) = &change.number {
                self.renamed = (!was.number.is_empty() && !number.is_empty()).then(|| (was.number.clone(), number.clone()));
                self.still = None;
            }
            out.change = Some((wires, change));
        }
        ui.add_space(6.0);
    }
}

/// How many connections would take `to` for `from`; none while no connection has `to` (the change was refused or undone).
fn still_numbered(session: &Session, from: &str, to: &str) -> usize {
    let (prj, an) = (&session.prj, &session.analysis);
    let points = openecraft_core::conndef::Index::all(prj);
    if !openecraft_core::wirenum::units(prj, &an.open).iter().any(|u| openecraft_core::wirenum::number_in(prj, &points, u) == to) {
        return 0;
    }
    openecraft_core::wirenum::carried(prj, &an.open, &an.netlist, from, to, None).0.len()
}

#[cfg(test)]
mod tests;
