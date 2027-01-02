//! The attributes of the texts, graphics and connection symbols of a page for the cards of `app::attrs`, and the panel of
//! several selected objects.

use super::{shape_title, Step};
use crate::app::attrs::{cards, collect, common, coordinates, field, kind_filter, routing, take_from, Attr, Env, PageEnv, PlaceRows, Spot};
use crate::app::properties_panel::steps::{self as property_steps, open_edit, properties_step, Edits, Open, PageRef};
use crate::app::properties_panel::{function_held, PropertiesState};
use openecraft_core::model::SymbolInst;
use openecraft_core::symbols::Func;
use openecraft_core::engine::Object;
use openecraft_core::geom::{p, P, R};
use openecraft_core::graphics::{self, LineTypeDef};
use openecraft_core::model::{DimKind, JunctionKind, Page, Project, Shape, ShapeKind};
use openecraft_core::netlist::{junctions, pin_designation};
use openecraft_core::translation::Suggestion;
use openecraft_core::{conndef, potentials, render};
use openecraft_i18n::tr;
use std::collections::{BTreeMap, BTreeSet};

/// What the attributes of an object read of its project and page.
pub struct On<'a> {
    pub line_types: &'a [LineTypeDef],
    /// The base point of the page, from which its coordinates count.
    pub origin: P,
    /// Real mm per mm on the page.
    pub scale: f32,
    /// The project of a symbol, whose function text may be held by another one.
    pub prj: Option<&'a Project>,
}

impl Default for On<'_> {
    fn default() -> Self {
        On { line_types: &[], origin: P::default(), scale: 1.0, prj: None }
    }
}

/// Shows `f` the coordinates of `q` from the base point of the page; gives how far they moved it.
fn point(spot: Spot, q: P, on: &On<'_>, f: &mut dyn FnMut(&mut Attr)) -> P {
    let before = q - on.origin;
    let mut now = before;
    coordinates(spot, &mut now, f);
    now - before
}

/// Shows `f` a size in real mm; gives the new one in mm of the page, if it changed.
fn size(attr: fn(f32) -> Attr, mm: f32, on: &On<'_>, f: &mut dyn FnMut(&mut Attr)) -> Option<f32> {
    let before = attr(mm * on.scale);
    let mut now = before.clone();
    f(&mut now);
    match now {
        Attr::Length(v) | Attr::Width(v) | Attr::Height(v) | Attr::Radius(v) if now != before => Some(v / on.scale),
        _ => None,
    }
}

/// The place and the size of a shape; the corners of a polyline are in its table of segments.
fn visit_geometry(s: &mut Shape, on: &On<'_>, f: &mut dyn FnMut(&mut Attr)) {
    match s.kind {
        ShapeKind::Line => {
            s.a = s.a + point(Spot::Start, s.a, on, f);
            s.b = s.b + point(Spot::End, s.b, on, f);
            let length = s.a.dist(s.b);
            if let Some(l) = size(Attr::Length, length, on, f).filter(|_| length > 0.0) {
                s.b = s.a + (s.b - s.a) * (l / length);
            }
        }
        ShapeKind::Circle | ShapeKind::Arc => {
            let d = point(Spot::Centre, s.a, on, f);
            (s.a, s.b) = (s.a + d, s.b + d);
            if let Some(r) = size(Attr::Radius, s.a.dist(s.b), on, f) {
                if s.kind == ShapeKind::Arc {
                    graphics::set_radius(s, r);
                } else {
                    s.b = s.a + p(r, 0.0);
                }
            }
            if let Some((start, end)) = graphics::segments::arc_angles(s) {
                let mut now = (start, end);
                field!(f, StartAngle, now.0);
                field!(f, EndAngle, now.1);
                if now != (start, end) {
                    graphics::segments::set_arc_angles(s, Some(now.0).filter(|a| *a != start), Some(now.1).filter(|a| *a != end));
                }
            }
        }
        ShapeKind::Rect | ShapeKind::Ellipse => {
            let r = R::from_points(s.a, s.b);
            // The corner of a turned shape is not where its coordinates say.
            if s.angle == 0.0 {
                let d = point(Spot::Position, r.min, on, f);
                (s.a, s.b) = (s.a + d, s.b + d);
            }
            let (width, height) = (size(Attr::Width, r.width(), on, f), size(Attr::Height, r.height(), on, f));
            if width.is_some() || height.is_some() {
                let r = R::from_points(s.a, s.b);
                let size = p(width.unwrap_or(r.width()), height.unwrap_or(r.height()));
                // A turned shape keeps its middle.
                let min = if s.angle == 0.0 { r.min } else { r.center() - size * 0.5 };
                (s.a, s.b) = (min, min + size);
            }
            field!(f, Angle, s.angle);
        }
        ShapeKind::Polyline | ShapeKind::Polygon | ShapeKind::Other(_) => {}
    }
}

/// Shows `f` every attribute of `object`, to read or to change it. What must be unique (a device tag, a wire
/// number) is none: it is edited for one object alone.
pub fn visit(object: &mut Object, on: &On<'_>, f: &mut dyn FnMut(&mut Attr)) {
    match object {
        Object::Text(t) => {
            t.pos = t.pos + point(Spot::Position, t.pos, on, f);
            field!(f, Text, t.text);
            field!(f, TextSize, t.size);
            field!(f, TextWidth, t.width_factor);
            field!(f, Align, t.align);
            field!(f, VAlign, t.valign);
            field!(f, Angle, t.angle);
            field!(f, WrapWidth, t.width);
            field!(f, Bold, t.bold);
            field!(f, Italic, t.italic);
            field!(f, Underline, t.underline);
            field!(f, Frame, t.frame);
            field!(f, Background, t.background);
            field!(f, Color, t.color);
            field!(f, Languages, t.languages);
            field!(f, Layer, t.layer);
        }
        Object::Shape(s) => {
            visit_geometry(s, on, f);
            let closed = graphics::shape_closed(s);
            if closed {
                let mut outline = !s.no_stroke;
                field!(f, Stroke, outline);
                s.no_stroke = !outline;
            }
            field!(f, Color, s.color);
            field!(f, LineWidth, s.width);
            let mut name = graphics::shape_line_type_key(s).to_string();
            let before = name.clone();
            field!(f, LineTypeName, name);
            if name != before {
                graphics::set_shape_line_type(s, &name, on.line_types);
            }
            field!(f, PatternLength, s.pattern_length);
            if graphics::takes_arrows(s) {
                field!(f, StartArrow, s.start_arrow);
                field!(f, EndArrow, s.end_arrow);
            }
            if closed {
                field!(f, Fill, s.fill);
                field!(f, FillColor, s.fill_color);
            }
            field!(f, Layer, s.layer);
        }
        Object::Dimension(d) => {
            if d.kind.is_linear() {
                field!(f, DimDirection, d.kind);
            } else if d.kind != DimKind::Angle {
                field!(f, DimRound, d.kind);
            }
            if d.kind != DimKind::Angle {
                field!(f, Scale, d.scale);
                field!(f, Unit, d.unit);
            }
            field!(f, Decimals, d.decimals);
            field!(f, DimText, d.text);
            field!(f, DimPrefix, d.prefix);
            field!(f, DimSuffix, d.suffix);
            field!(f, DimEnds, d.end);
            field!(f, Distance, d.offset);
            field!(f, Layer, d.layer);
        }
        Object::Image(i) => {
            if i.angle == 0.0 {
                let d = point(Spot::Position, i.a, on, f);
                (i.a, i.b) = (i.a + d, i.b + d);
            }
            // The aspect ratio is kept.
            let was = i.b - i.a;
            let mut size = was;
            field!(f, Width, size.x);
            field!(f, Height, size.y);
            if size.x != was.x {
                size = graphics::image_size(i.px, size.x);
            } else if size.y != was.y && i.px[1] > 0 {
                size.x = size.y * i.px[0] as f32 / i.px[1] as f32;
            }
            if size != was {
                let min = if i.angle == 0.0 { i.a } else { R::from_points(i.a, i.b).center() - size * 0.5 };
                (i.a, i.b) = (min, min + size);
            }
            field!(f, Angle, i.angle);
            field!(f, Layer, i.layer);
        }
        Object::Symbol(s) => {
            // Only shown: it is written to the function ([`PropertiesState::object_cards`]).
            if let Some(prj) = on.prj {
                f(&mut Attr::FunctionText(prj.function_of(s).function_text.clone()));
            }
            field!(f, Mirror, s.mirror);
        }
        Object::Wire(w) => {
            field!(f, WireColor, w.color);
            field!(f, CrossSection, w.cross_section);
            field!(f, WireType, w.wire_type);
            field!(f, Class, w.class);
        }
        // One for the number only holds no other value.
        Object::ConnDef(c) if c.number_only => {}
        Object::ConnDef(c) => {
            field!(f, WireColor, c.color);
            field!(f, CrossSection, c.cross_section);
            field!(f, WireType, c.wire_type);
            field!(f, Class, c.class);
            field!(f, Layer, c.layer);
        }
        Object::Junction(j) => {
            let tee = j.kind == JunctionKind::Tee;
            if tee {
                field!(f, Direction, j.dir);
            }
            let before = routing(j);
            let mut attr = before.clone();
            f(&mut attr);
            let changed = attr != before;
            if let Attr::Routing(new) = attr {
                if changed {
                    j.variant = new.variant;
                    j.dir = if tee { j.dir } else { new.dir };
                }
            }
            if tee || j.connects() {
                field!(f, Dot, j.dot);
            }
        }
        _ => {}
    }
}

/// What can be done with an object beside changing its attributes: like these, the panel offers what all objects have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// Into a cable or out of it.
    Cable,
    /// Into a harness or out of it.
    Harness,
}

fn actions(object: &Object) -> &'static [Action] {
    match object {
        Object::Wire(_) => &[Action::Cable, Action::Harness],
        _ => &[],
    }
}

/// The actions every one of `objects` has.
pub fn common_actions(objects: &[Object]) -> Vec<Action> {
    let first = objects.first().map_or(&[][..], actions);
    first.iter().filter(|a| objects.iter().all(|o| actions(o).contains(a))).copied().collect()
}

/// What the kind filter calls a symbol: its function where that is a kind of its own, else the group of the symbol library.
fn symbol_kind(prj: &Project, s: &SymbolInst) -> &'static str {
    let Some(def) = prj.symbol(&s.sym) else { return tr("Symbol") };
    match s.func(&def) {
        func @ (Func::Interruption | Func::Potential | Func::Junction | Func::Terminal | Func::Plc | Func::Plug(_) | Func::Connection) => func.title(),
        _ => def.category.title(),
    }
}

/// The selected objects of a page by the name of their kind.
pub fn kinds(prj: &Project, pg: &Page, selection: &BTreeSet<u64>) -> BTreeMap<String, Vec<u64>> {
    let mut kinds = BTreeMap::<String, Vec<u64>>::new();
    let mut add = |kind: &str, id: u64| {
        if selection.contains(&id) {
            kinds.entry(kind.to_string()).or_default().push(id);
        }
    };
    pg.symbols.iter().filter(|s| selection.contains(&s.id)).for_each(|s| add(symbol_kind(prj, s), s.id));
    pg.wires.iter().for_each(|w| add(tr("Wire"), w.id));
    pg.texts.iter().for_each(|t| add(tr("Text"), t.id));
    if let Some(g) = pg.graphics_ready() {
        g.shapes().iter().for_each(|s| add(shape_title(s), s.id));
        g.dimensions().iter().for_each(|d| add(tr("Dimension"), d.id));
        g.images().iter().for_each(|i| add(tr("Image"), i.id));
        g.ref_drawings().iter().for_each(|r| add(tr("Reference drawing"), r.id));
    }
    pg.conn_defs.iter().for_each(|c| add(tr("Connection definition point"), c.id));
    pg.cable_defs.iter().for_each(|c| add(tr("Cable definition"), c.id));
    pg.junctions.iter().for_each(|j| add(junctions::kind_name(j.kind), j.id));
    pg.structure_boxes.iter().for_each(|b| add(tr("Structure box"), b.id));
    pg.macro_boxes.iter().for_each(|b| add(tr("Macro box"), b.id));
    pg.regions.iter().for_each(|r| add(tr("Region"), r.id));
    kinds
}

/// The objects of `ids` that have attributes; None: one of them has none.
fn objects(pg: &Page, ids: &BTreeSet<u64>) -> Option<Vec<Object>> {
    let mut found = Vec::new();
    let has = |id: &u64| ids.contains(id);
    found.extend(pg.texts.iter().filter(|t| has(&t.id)).map(|t| Object::Text(Box::new(t.clone()))));
    if let Some(g) = pg.graphics_ready() {
        found.extend(g.shapes().iter().filter(|s| has(&s.id)).map(|s| Object::Shape(Box::new(s.clone()))));
        found.extend(g.dimensions().iter().filter(|d| has(&d.id)).map(|d| Object::Dimension(Box::new(d.clone()))));
        found.extend(g.images().iter().filter(|i| has(&i.id)).map(|i| Object::Image(Box::new(i.clone()))));
    }
    found.extend(pg.symbols.iter().filter(|s| has(&s.id)).map(|s| Object::Symbol(Box::new(s.clone()))));
    found.extend(pg.wires.iter().filter(|w| has(&w.id)).map(|w| Object::Wire(Box::new(w.clone()))));
    found.extend(pg.conn_defs.iter().filter(|c| has(&c.id)).map(|c| Object::ConnDef(Box::new(c.clone()))));
    found.extend(pg.junctions.iter().filter(|j| has(&j.id)).map(|j| Object::Junction(Box::new(j.clone()))));
    (found.len() == ids.len()).then_some(found)
}

/// The step that puts the items of `selection` that are on a layer onto `layer`, as the Properties pane does.
pub fn layer_step(prj: &Project, page: usize, selection: &BTreeSet<u64>, layer: &str) -> Option<Step> {
    let pg = prj.pages.get(page)?;
    let ids = selection.iter().copied().filter(|id| graphics::item_layer(pg, *id).is_some_and(|l| l != layer)).collect();
    let chosen = [Attr::Layer(layer.to_string())];
    let objects: Vec<_> = objects(pg, &ids)?
        .into_iter()
        .map(|before| {
            let mut after = before.clone();
            visit(&mut after, &On::default(), &mut take_from(&chosen));
            (before, after)
        })
        .collect();
    (!objects.is_empty()).then_some(Step::Several { page, routing: false, objects })
}

impl PropertiesState<'_> {
    /// The choice of a kind of the selected objects and the cards of the attributes the shown ones share; gives the shown
    /// ones. The selection stays as it is.
    pub fn several_properties(&mut self, ui: &mut egui::Ui, pi: usize, out: &mut Edits) -> BTreeSet<u64> {
        let pg = &self.session.prj.pages[pi];
        let kinds = kinds(&self.session.prj, pg, &self.editor.selection);
        let counts: Vec<(String, usize)> = kinds.iter().map(|(kind, ids)| (kind.clone(), ids.len())).collect();
        let shown: BTreeSet<u64> = match kind_filter(ui, &self.editor.selection, &counts) {
            Some(kind) => kinds[&kind].iter().copied().collect(),
            None => self.editor.selection.clone(),
        };
        if let Some(objects) = objects(pg, &shown) {
            let actions = common_actions(&objects);
            self.object_cards(ui, pi, objects, &[], None);
            self.object_actions(ui, pi, &shown, &actions, out);
        }
        shown
    }

    /// The buttons of `actions` for the objects `ids`.
    fn object_actions(&self, ui: &mut egui::Ui, pi: usize, ids: &BTreeSet<u64>, actions: &[Action], out: &mut Edits) {
        let prj = &self.session.prj;
        let page = PageRef::of(prj, pi);
        for action in actions {
            let (tags, assign, remove, none, hint): (Vec<&String>, _, _, _, _) = match action {
                Action::Cable => (
                    prj.cables.iter().map(|c| &c.tag).collect(),
                    tr("Assign to cable"),
                    tr("Remove from cable"),
                    tr("No cables yet – Connections › Cables"),
                    tr("The wires get the free cores of the cable in order (left to right)"),
                ),
                Action::Harness => (
                    prj.harnesses.iter().map(|h| &h.tag).collect(),
                    tr("Assign to harness"),
                    tr("Remove from harness"),
                    tr("No harnesses yet – Connections › Harnesses"),
                    tr("Connections whose two ends are both on selected wires"),
                ),
            };
            // The tag chosen; empty: out of it.
            let mut chosen = None;
            ui.horizontal_wrapped(|ui| {
                let menu = ui.menu_button(assign, |ui| {
                    for tag in &tags {
                        if ui.button(prj.structures.notation.show(tag)).clicked() {
                            chosen = Some((*tag).clone());
                        }
                    }
                    if tags.is_empty() {
                        ui.weak(none);
                    }
                });
                menu.response.on_hover_text(hint);
                if ui.button(remove).clicked() {
                    chosen = Some(String::new());
                }
            });
            let Some(tag) = chosen else { continue };
            // In the order of the page: so the wires get the free cores.
            let wires: Vec<u64> = prj.pages[pi].wires.iter().map(|w| w.id).filter(|id| ids.contains(id)).collect();
            out.steps.push(match action {
                Action::Cable if tag.is_empty() => property_steps::Step::LeaveCable { page, wires },
                Action::Cable => property_steps::Step::AssignCores { page, wires, cable: tag },
                Action::Harness => {
                    let conns = openecraft_core::harness::connections_at(&self.session.prj, &self.session.analysis, pi, ids);
                    let ends: Vec<(String, String)> = conns
                        .iter()
                        .map(|&i| {
                            let c = &self.session.analysis.connections[i];
                            (pin_designation(&self.session.prj, c.a), pin_designation(&self.session.prj, c.b))
                        })
                        .collect();
                    property_steps::Step::Harness { ends, tag }
                }
            });
        }
    }

    /// The cards of the attributes `objects` share, without those `but`; a change goes to all of them in one step. Every
    /// panel of a page shows the attributes [`visit`] names through this one, whatever the kind and number of its objects.
    pub fn object_cards(&mut self, ui: &mut egui::Ui, pi: usize, objects: Vec<Object>, but: &[Attr], place: Option<PlaceRows<'_>>) {
        let (chosen, suggested) = self.attr_cards(ui, pi, &objects, but, place);
        let (texts, chosen): (Vec<Attr>, Vec<Attr>) = chosen.into_iter().partition(|a| matches!(a, Attr::FunctionText(_)));
        for text in texts {
            // The function of a symbol may be held by another one.
            let Attr::FunctionText(text) = text else { continue };
            let text = Open::FunctionText { page: PageRef::of(&self.session.prj, pi), symbols: objects.iter().map(Object::id).collect(), text };
            let written = match suggested.clone() {
                Some(chosen) => properties_step(self.session, self.plugins, self.parts_db, property_steps::Step::Suggestion { text, chosen }).map(|_| ()),
                None => open_edit(self.session, text),
            };
            if let Err(error) = written {
                self.asked.error(error);
            }
        }
        if chosen.is_empty() {
            return;
        }
        let routing = chosen.iter().any(|a| matches!(a, Attr::Routing(_)));
        let line_types = self.session.prj.line_types.clone();
        let (origin, scale) = self.measures(pi);
        let changed = objects.into_iter().map(|before| {
            let mut after = before.clone();
            visit(&mut after, &On { line_types: &line_types, origin, scale, prj: None }, &mut take_from(&chosen));
            (before, after)
        });
        self.drawing_steps(vec![Step::Several { page: pi, routing, objects: changed.collect() }]);
    }

    /// The base point and the scale of the page.
    fn measures(&self, pi: usize) -> (P, f32) {
        let pg = &self.session.prj.pages[pi];
        (self.editor.coords.origin(pg.id), graphics::page_scale(pg))
    }

    /// Draws the cards of [`PropertiesState::object_cards`] and gives what was chosen, without writing it.
    pub fn attr_cards(&self, ui: &mut egui::Ui, pi: usize, objects: &[Object], but: &[Attr], place: Option<PlaceRows<'_>>) -> (Vec<Attr>, Option<Suggestion>) {
        let prj = &self.session.prj;
        let layers = graphics::layer_names(prj);
        let (origin, scale) = self.measures(pi);
        let on = On { line_types: &prj.line_types, origin, scale, prj: Some(prj) };
        let mut attrs = common(objects.iter().map(|o| collect(|f| visit(&mut o.clone(), &on, f))));
        attrs.retain(|s| !but.iter().any(|b| b.same(&s.attr)));
        if attrs.is_empty() && place.is_none() {
            if objects.len() > 1 {
                ui.weak(tr("The selected objects have no property in common; choose one kind in the list above."));
            }
            return Default::default();
        }
        let layer = attrs.iter().find_map(|s| if let Attr::Layer(layer) = &s.attr { Some(layer.clone()) } else { None }).unwrap_or_default();
        let shape = objects.iter().find_map(|o| if let Object::Shape(s) = o { Some(Shape { width: 0.0, ..(**s).clone() }) } else { None });
        let pg = &prj.pages[pi];
        let wire = objects.iter().find_map(|o| match o {
            Object::Wire(w) => Some(w.id),
            Object::ConnDef(c) => conndef::wire_of(pg, c).map(|w| w.id),
            _ => None,
        });
        let an = &self.session.analysis;
        let env = PageEnv {
            layers: &layers,
            line_types: &prj.line_types,
            line_width: shape.map_or(render::SYMBOL_W, |s| render::shape_width(&s, graphics::Look::of(prj, &s.layer))),
            color: graphics::color(prj, &layer),
            prj,
            auto: wire.map(|w| potentials::props_of_wire(prj, &an.netlist, &an.open, w)).unwrap_or_default(),
            data: wire.map(|w| super::wire_data(ui, self.session, w)).unwrap_or_default(),
            held: objects.iter().find_map(|o| if let Object::Symbol(s) = o { function_held(prj, &self.limits, pi, s) } else { None }),
            suggested: Default::default(),
        };
        let env = Env { page: Some(env) };
        let chosen = cards(ui, &mut attrs, place, &env);
        (chosen, env.page.and_then(|page| page.suggested.into_inner()))
    }
}

#[cfg(test)]
mod tests;
