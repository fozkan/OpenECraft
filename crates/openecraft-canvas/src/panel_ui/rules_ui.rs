//! The routing network in the panel layout (roadmap 2.27): drawn in the front and the 3D view
//! with its load, its junctions and what is closed; the list of the routing rules, the rules
//! that decided the way of a wire or cable, and leading a wire by choosing a duct or path.

use super::routing_ui::{RouteLine, RouteRef};
use super::{fill_color, wire_highlight, PanelUi, View};
use egui::{Color32, Pos2, Rect, RichText, Shape, Stroke};
use openecraft_core::analysis::Analysis;
use openecraft_core::engine::CopyOnWrite;
use openecraft_core::geom::{dist_to_segment, p, P};
use openecraft_core::harness::Harness;
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::Project;
use openecraft_core::panel::route_rules::{self, Laid};
use openecraft_core::panel::{self, DuctRuns, Enclosure, EnclosureExt, Face, ItemKind, Layout, Network};
use openecraft_core::routing3d::{self, Class, RoutedItem, RouteKind, RouteRule, RouteStep, RuleTarget, Take};
use openecraft_i18n::{tr, tr_fmt, Lang};
use openecraft_ui::icons::{self, Icon};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Which rule gets a step.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Led {
    /// The one of the wire with this key (and its potential and class), a new one if it has none.
    Wire(String, String, Class),
    Rule(u64),
}

/// The duct or path clicked next becomes a step of a rule.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RulePick {
    pub of: Led,
    pub take: Take,
}

type Runs = Rc<BTreeMap<usize, Vec<DuctRuns>>>;

/// What the network of the front view was drawn for: the analysis, the selected wire, the fill
/// limit and the enclosure.
type DrawnFor = (u64, Option<usize>, f32, Enclosure);
/// What the problems were told for: the analysis, the language (they name ducts and paths), the layout and the harnesses.
type ToldFor = (u64, Lang, Layout, Vec<Harness>);

/// What is worked out of an analysis and shown in every frame, kept until something it was read
/// from changes: the analysis, or the layout or a harness edited since.
#[derive(Clone, Default)]
pub(super) struct Kept {
    /// What runs through the ducts, by the analysis.
    runs: RefCell<Option<(u64, Runs)>>,
    drawing: RefCell<Option<(DrawnFor, Drawing)>>,
    problems: RefCell<Option<(ToldFor, Rc<Vec<Issue>>)>>,
}

impl Kept {
    fn runs(&self, prj: &Project, an: &Analysis) -> Runs {
        let mut kept = self.runs.borrow_mut();
        match &*kept {
            Some((id, runs)) if *id == an.id => runs.clone(),
            _ => {
                let runs = Rc::new(panel::duct_runs(&an.wiring, &routing3d::duct_contents(prj, &an.routing)));
                *kept = Some((an.id, runs.clone()));
                runs
            }
        }
    }

    fn problems(&self, prj: &Project, an: &Analysis) -> Rc<Vec<Issue>> {
        let mut kept = self.problems.borrow_mut();
        match &*kept {
            Some(((id, lang, layout, harnesses), problems)) if *id == an.id && *lang == openecraft_i18n::lang() && *layout == prj.layout && *harnesses == prj.harnesses => problems.clone(),
            _ => {
                let problems = Rc::new(routing3d::manual::rule_problems(prj, an));
                *kept = Some(((an.id, openecraft_i18n::lang(), prj.layout.clone(), prj.harnesses.clone()), problems.clone()));
                problems
            }
        }
    }
}

/// How far beside a path (pixels) it is still chosen.
const PICK: f32 = 4.0;

/// A stretch or junction of the network without a load.
const EMPTY: Color32 = Color32::from_rgb(120, 130, 145);

/// A stretch of the network as it is drawn.
struct Line {
    ends: [[f32; 3]; 2],
    /// Its load and the load allowed, percent; `None`: nothing runs along it.
    load: Option<(f32, f32)>,
    /// The selected wire runs along it.
    chosen: bool,
}

impl Line {
    fn color(&self) -> Color32 {
        self.load.map_or(EMPTY, |(percent, limit)| fill_color(percent, limit))
    }
}

/// The stretches of a network and its junctions.
type Drawing = Rc<(Vec<Line>, Vec<[f32; 3]>)>;

fn lead(prj: &mut Project, pick: &RulePick, object: u64) {
    match &pick.of {
        Led::Wire(key, potential, class) => {
            route_rules::lead_wire(prj, key, (potential, *class), pick.take, object);
        }
        Led::Rule(id) => route_rules::set_step(&mut prj.layout, *id, pick.take, object),
    }
}

/// The cable ducts, routing paths and door crossings of the line-up of enclosure `ei` a rule can name.
fn objects(prj: &Project, ei: usize) -> Vec<(u64, String)> {
    let named = |id: u64| route_rules::object_name(&prj.layout, id).map(|(_, name)| (id, name));
    let of = |k: usize| {
        let e = &prj.layout.enclosures[k];
        let ducts = e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == Face::Plate).map(|i| i.id);
        let paths = e.paths.iter().filter(|x| x.face.is_none()).map(|x| x.id);
        ducts.chain(paths).chain(e.door_crossings.iter().map(|c| c.id)).filter_map(named).collect::<Vec<_>>()
    };
    panel::lineup_of(&prj.layout, ei).into_iter().flat_map(of).collect()
}

/// The duct or path of the mounting plate at `q`; a path lies over the ducts.
fn object_at(prj: &Project, ei: usize, q: P, tol: f32) -> Option<u64> {
    let e = &prj.layout.enclosures[ei];
    let on = |x: &&routing3d::RoutingPath| x.points.windows(2).any(|s| dist_to_segment(q, e.over_plate(s[0]).0, e.over_plate(s[1]).0) <= x.width / 2.0 + tol);
    let duct = || e.items.iter().find(|i| i.kind == ItemKind::Duct && i.face == Face::Plate && i.x <= q.x && q.x <= i.x + i.w && i.y <= q.y && q.y <= i.y + i.h).map(|i| i.id);
    e.paths.iter().filter(|x| x.face.is_none()).find(on).map(|x| x.id).or_else(duct)
}

fn step_text(prj: &Project, step: &RouteStep) -> Option<String> {
    let (take, name) = match step {
        RouteStep::Object { take, object } => (*take, route_rules::object_name(&prj.layout, *object).map(|(_, name)| name)),
        RouteStep::Segment { take, segment } => (*take, openecraft_core::harness::rules::segment_text(prj, *segment)),
        _ => return None,
    };
    let name = name.unwrap_or_else(|| tr("gone").to_string());
    Some(take_text(take, &name))
}

fn take_text(take: Take, name: &str) -> String {
    match take {
        Take::Through => tr_fmt!("through: {}", name),
        Take::Avoid => tr_fmt!("not through: {}", name),
    }
}

/// The rules that decided the way of a wire or cable, and their steps that could not be followed.
fn decided(ui: &mut egui::Ui, prj: &Project, laid: &Laid) {
    let number = |id: u64| prj.layout.route_rules.iter().position(|r| r.id == id).map(|n| n + 1);
    for s in route_rules::held(&prj.layout, laid) {
        if let Some(n) = number(s.rule) {
            ui.label(tr_fmt!("Led by routing rule {}, {}", n, step_text(prj, &RouteStep::Object { take: s.take, object: s.object }).unwrap_or_default()));
        }
    }
    for (s, by) in &laid.ruled.skipped {
        let Some(n) = number(s.rule) else { continue };
        let text = match by.and_then(number) {
            Some(higher) => tr_fmt!("Routing rule {}: step {} is overruled by routing rule {}", n, s.index + 1, higher),
            None => tr_fmt!("Routing rule {}: step {} is skipped", n, s.index + 1),
        };
        ui.colored_label(crate::style::warning(), text);
    }
}

/// The rules that decided the way of a cable, in its properties.
pub(super) fn cable_rules(ui: &mut egui::Ui, prj: &Project, an: &Analysis, it: &RoutedItem) {
    let mut cores = an.wiring.iter().filter(|w| w.cable == it.key).map(|w| w.potential.as_str());
    let first = cores.next().unwrap_or_default();
    let potential = if cores.all(|p| p == first) { first } else { "" };
    decided(ui, prj, &Laid { kind: RouteKind::Cable, key: &it.key, potential, class: it.class, enclosures: &it.enclosures, ruled: &it.ruled });
}

/// What the list of the rules was asked for.
enum Asked {
    Move(usize, usize),
    Remove(usize),
    RemoveStep(usize, usize),
    Add(RuleTarget),
}

impl PanelUi {
    /// The network of the front view, kept while nothing it shows changes.
    fn drawing(&self, prj: &Project, an: &Analysis, ei: usize) -> Drawing {
        let (wire, limit, e) = (self.wire_index(an), prj.layout.duct_fill_limit, &prj.layout.enclosures[ei]);
        let mut kept = self.kept.drawing.borrow_mut();
        match &*kept {
            Some(((id, w, l, of), drawing)) if (*id, *w, *l) == (an.id, wire, limit) && of == e => drawing.clone(),
            _ => {
                let drawing = Rc::new(self.network(prj, an, ei));
                *kept = Some(((an.id, wire, limit, e.clone()), drawing.clone()));
                drawing
            }
        }
    }

    fn network(&self, prj: &Project, an: &Analysis, ei: usize) -> (Vec<Line>, Vec<[f32; 3]>) {
        let e = &prj.layout.enclosures[ei];
        let net = Network::new(e);
        let (lines, junctions) = net.drawn();
        let runs = self.kept.runs(prj, an);
        let limit = prj.layout.duct_fill_limit;
        let wire = self.wire_index(an).map(|i| &an.wiring[i]);
        let load = |s: &panel::Drawn| {
            let (area, room, limit) = if s.path {
                let used = an.routing.paths.iter().find(|u| u.enclosure == ei && u.path == s.object);
                used.map_or((0.0, 0.0, 100.0), |u| (u.area, u.capacity, 100.0))
            } else {
                let area = runs.get(&ei).and_then(|r| r.iter().find(|r| r.duct == s.object)).map_or(0.0, |r| r.load_between(s.span.0, s.span.1));
                (area, e.item(s.object).map_or(0.0, panel::duct_capacity), limit)
            };
            (area > 0.0 && room > 0.0).then(|| (area / room * 100.0, limit))
        };
        let chosen = |s: &panel::Drawn| wire.is_some_and(|w| w.stretches().any(|(k, r)| k == ei && net.carries(s, r)));
        (lines.iter().map(|s| Line { ends: s.ends, load: load(s), chosen: chosen(s) }).collect(), junctions)
    }

    /// The network over the mounting plate: its stretches in the colour of their load, the way of
    /// the selected wire marked, its junctions, and the closed paths dashed.
    pub(super) fn draw_network_2d(&self, painter: &egui::Painter, prj: &Project, an: &Analysis, ei: usize, to_screen: &dyn Fn(P) -> Pos2) {
        let e = &prj.layout.enclosures[ei];
        let at = |q: [f32; 3]| to_screen(e.over_plate(q).0);
        let drawing = self.drawing(prj, an, ei);
        let (lines, junctions) = &*drawing;
        for l in lines.iter().filter(|l| l.chosen) {
            painter.line_segment(l.ends.map(at), Stroke::new(9.0, wire_highlight().gamma_multiply(0.35)));
        }
        for l in lines {
            painter.line_segment(l.ends.map(at), Stroke::new(2.5, l.color()));
        }
        for q in junctions {
            painter.circle(at(*q), 4.0, Color32::WHITE, Stroke::new(1.5, EMPTY));
        }
        for path in e.paths.iter().filter(|x| x.closed && x.face.is_none()) {
            let pts: Vec<Pos2> = path.points.iter().map(|q| at(*q)).collect();
            painter.extend(Shape::dashed_line(&pts, Stroke::new(2.5, crate::style::error()), 6.0, 5.0));
        }
    }

    /// The networks of the enclosures `shown` in the 3D view, on top of what is in them.
    pub(super) fn network_lines_3d(&self, prj: &Project, an: &Analysis, shown: &[usize], to_view: &dyn Fn(Option<usize>, [f32; 3]) -> [f32; 3]) -> Vec<RouteLine> {
        let mut out = Vec::new();
        if !self.show_network {
            return out;
        }
        let pos = panel::positions(&prj.layout);
        for &k in shown.iter().filter(|&&k| !prj.layout.enclosures[k].is_room()) {
            self.network_of_3d(prj, an, k, &|q| to_view(Some(k), [q[0] + pos[k][0], q[1] + pos[k][1], q[2] + pos[k][2]]), &mut out);
        }
        out
    }

    fn network_of_3d(&self, prj: &Project, an: &Analysis, ei: usize, g: &dyn Fn([f32; 3]) -> [f32; 3], out: &mut Vec<RouteLine>) {
        let mut line = |points: Vec<[f32; 3]>, color: Color32, width: f32| {
            out.push(RouteLine { points, color, stripe: None, width, diameter: 0.0, bends: Vec::new(), rest: [0.0; 3], below: f32::INFINITY, on_top: true, target: RouteRef::None, looks: Default::default(), as_is: false, open: Vec::new(), tied: false, layer: 0, leave: [[0.0; 3]; 2], into: [0.0; 2], ends: Default::default(), turns: Vec::new() });
        };
        let (lines, junctions) = self.network(prj, an, ei);
        for l in lines {
            line(l.ends.map(g).to_vec(), l.color(), 3.0);
        }
        for q in junctions {
            for axis in 0..3 {
                let end = |by: f32| {
                    let mut q = q;
                    q[axis] += by;
                    g(q)
                };
                line(vec![end(-6.0), end(6.0)], EMPTY, 2.0);
            }
        }
        for path in prj.layout.enclosures[ei].paths.iter().filter(|x| x.closed && x.face.is_none()) {
            line(path.points.iter().map(|q| g(*q)).collect(), crate::style::error(), 3.0);
        }
    }

    /// The duct or path under the pointer (`at`, plate coordinates) while one is chosen for a rule.
    pub(super) fn draw_rule_pick(&self, painter: &egui::Painter, prj: &Project, ei: usize, at: Option<P>, to_screen: &dyn Fn(P) -> Pos2) {
        let Some(found) = at.filter(|_| self.rule_pick.is_some()).and_then(|q| object_at(prj, ei, q, PICK / self.zoom)) else { return };
        let e = &prj.layout.enclosures[ei];
        if let Some(d) = e.item(found) {
            let r = Rect::from_two_pos(to_screen(p(d.x, d.y)), to_screen(p(d.x + d.w, d.y + d.h)));
            painter.rect_stroke(r, 0.0, Stroke::new(2.5, wire_highlight()), egui::StrokeKind::Inside);
        } else if let Some(path) = e.paths.iter().find(|x| x.id == found) {
            painter.add(Shape::line(path.points.iter().map(|q| to_screen(e.over_plate(*q).0)).collect(), Stroke::new(4.0, wire_highlight())));
        }
    }

    /// The click (at `at`, plate coordinates) that chooses the duct or path of a rule in the front view.
    pub(super) fn pick_for_rule(&mut self, resp: &egui::Response, prj: &mut CopyOnWrite<'_>, ei: usize, at: Option<P>) {
        let Some(at) = at.filter(|_| resp.clicked()) else { return };
        match object_at(prj, ei, at, PICK / self.zoom) {
            Some(id) => {
                if let Some(pick) = self.rule_pick.take() {
                    lead(prj.write(), &pick, id);
                    self.status.clear();
                }
            }
            None => self.status = tr("No cable duct or routing path here").into(),
        }
    }

    /// A menu of the ducts and paths a rule can take or avoid; the first entry chooses one by a
    /// click in the front view.
    fn step_menu(&mut self, ui: &mut egui::Ui, prj: &mut Project, ei: usize, text: &str, pick: &RulePick) {
        let on = self.rule_pick.as_ref() == Some(pick);
        ui.menu_button(if on { RichText::new(text).color(wire_highlight()) } else { RichText::new(text) }, |ui| {
            if icons::text_button(ui, Icon::Select, tr("Choose on the mounting plate")).clicked() {
                self.pick_step(pick.clone());
                ui.close();
            }
            ui.separator();
            let all = objects(prj, ei);
            if all.is_empty() {
                ui.weak(tr("No cable ducts or routing paths"));
            }
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for (id, name) in all {
                    if ui.button(name).clicked() {
                        lead(prj, pick, id);
                        self.end_rule_pick();
                        ui.close();
                    }
                }
            });
        });
    }

    /// Waits no longer for a click on a duct or path, nor asks for one. Whether it did.
    pub(super) fn end_rule_pick(&mut self) -> bool {
        let waited = self.rule_pick.take().is_some();
        if waited {
            self.status.clear();
        }
        waited
    }

    /// Waits for a click on a duct or path of the mounting plate; the wire stays selected.
    pub(super) fn pick_step(&mut self, pick: RulePick) {
        let wire = self.selected_wire.clone();
        self.set_tool(super::Tool::Select);
        self.view = View::Front;
        self.site = false;
        self.show_face(Face::Plate, false);
        self.selected_wire = wire;
        self.rule_pick = Some(pick);
        self.status = tr("Click a cable duct or routing path on the mounting plate (Esc: cancel)").into();
    }

    /// In the properties of a wire: the rules that decided its way, and leading it another way.
    pub(super) fn wire_rules(&mut self, ui: &mut egui::Ui, prj: &mut Project, an: &Analysis, wi: usize) {
        let w = &an.wiring[wi];
        if !w.cable.is_empty() {
            return;
        }
        let key = routing3d::wire_key(w);
        let enclosures: Vec<usize> = w.stretches().map(|(k, _)| k).collect();
        let class = panel::network::class_of_net(prj, &w.net);
        decided(ui, prj, &Laid { kind: RouteKind::Wire, key: &key, potential: &w.potential, class, enclosures: &enclosures, ruled: &w.ruled });
        ui.horizontal(|ui| {
            for (take, text) in [(Take::Through, tr("Lead through")), (Take::Avoid, tr("Keep out of"))] {
                self.step_menu(ui, prj, w.enclosure, text, &RulePick { of: Led::Wire(key.clone(), w.potential.clone(), class), take });
            }
        })
        .response
        .on_hover_text(tr("Puts the wire on another way by a routing rule for it"));
    }

    /// The routing rules in the order of their priority.
    pub(super) fn rules_section(&mut self, ui: &mut egui::Ui, prj: &mut Project, an: &Analysis, ei: usize) {
        egui::CollapsingHeader::new(tr("Routing rules")).id_salt("routerules").default_open(!prj.layout.route_rules.is_empty()).show(ui, |ui| {
            ui.weak(tr("Where two rules disagree, the higher one wins."));
            let problems = self.kept.problems(prj, an);
            let rules: Vec<RouteRule> = prj.layout.route_rules.clone();
            let mut asked = None;
            for (n, r) in rules.iter().enumerate() {
                ui.push_id(r.id, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}  {}", n + 1, route_rules::target_text(r))).strong());
                        if ui.add_enabled_ui(n > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                            asked = Some(Asked::Move(n, n - 1));
                        }
                        if ui.add_enabled_ui(n + 1 < rules.len(), |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                            asked = Some(Asked::Move(n, n + 1));
                        }
                        if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                            asked = Some(Asked::Remove(n));
                        }
                    });
                    ui.indent("steps", |ui| {
                        if r.lays() {
                            let (points, _, beside) = r.laid();
                            let routes: Vec<String> = r.leaders().map(|l| l.as_str().replace('|', " – ")).collect();
                            ui.label(match beside {
                                Some(_) => tr_fmt!("laid by hand beside {}", routes.join(", ")),
                                None => tr_fmt!("laid by hand, control points: {}", points.len()),
                            });
                        }
                        for (k, text) in r.steps.iter().enumerate().filter_map(|(k, s)| Some((k, step_text(prj, s)?))) {
                            ui.horizontal(|ui| {
                                ui.label(text);
                                if icons::button(ui, Icon::Close, tr("Remove this step")).clicked() {
                                    asked = Some(Asked::RemoveStep(n, k));
                                }
                            });
                        }
                        ui.add_enabled_ui(!r.lays(), |ui| ui.horizontal(|ui| {
                            for (take, text) in [(Take::Through, tr("Lead through")), (Take::Avoid, tr("Keep out of"))] {
                                self.step_menu(ui, prj, ei, text, &RulePick { of: Led::Rule(r.id), take });
                            }
                        }));
                        for i in problems.iter().filter(|i| i.objects.contains(&r.id)) {
                            let text = RichText::new(i.message());
                            ui.label(if i.severity == Severity::Info { text.weak() } else { text.color(crate::style::warning()) });
                        }
                    });
                });
            }
            ui.menu_button(tr("New rule"), |ui| {
                let mut add = |ui: &mut egui::Ui, text: String, target: RuleTarget| {
                    if ui.button(text).clicked() {
                        asked = Some(Asked::Add(target));
                        ui.close();
                    }
                };
                add(ui, tr("All wires").into(), RuleTarget::Wires);
                add(ui, tr("All cables").into(), RuleTarget::Cables);
                ui.menu_button(tr("Class"), |ui| {
                    for c in Class::ALL.into_iter().filter(|c| *c != Class::Fluid) {
                        add(ui, c.title().into(), RuleTarget::Class(c));
                    }
                });
                ui.menu_button(tr("Potential"), |ui| {
                    let all: BTreeSet<&str> = an.wiring.iter().map(|w| w.potential.as_str()).filter(|p| !p.is_empty()).collect();
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        for potential in all {
                            add(ui, potential.into(), RuleTarget::Potential(potential.into()));
                        }
                    });
                });
            });
            if asked.is_some() {
                routing3d::manual::remember(prj, &an.routing);
            }
            self.change_rules(prj, asked);
        });
    }

    fn change_rules(&mut self, prj: &mut Project, asked: Option<Asked>) {
        match asked {
            Some(Asked::Move(from, to)) => prj.layout.route_rules.swap(from, to),
            Some(Asked::Remove(n)) => {
                let gone = prj.layout.route_rules.remove(n).id;
                if self.rule_pick.as_ref().is_some_and(|x| x.of == Led::Rule(gone)) {
                    self.end_rule_pick();
                }
            }
            Some(Asked::RemoveStep(n, k)) => {
                let r = &mut prj.layout.route_rules[n];
                r.steps.remove(k);
                // The rule of one wire is nothing without a step; a general one waits for its next.
                if r.steps.is_empty() && r.wire().is_some() {
                    prj.layout.route_rules.remove(n);
                }
            }
            Some(Asked::Add(applies_to)) => {
                let id = prj.new_id();
                prj.layout.route_rules.push(RouteRule { id, applies_to, ..Default::default() });
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests;
