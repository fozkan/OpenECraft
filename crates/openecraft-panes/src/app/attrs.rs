//! The attributes of drawn elements as sets, and the cards of the property panel drawn from such a set: for one element, a
//! selection or a drawing tool. The symbol editor and the page share them; each names the attributes of its own elements
//! (`symbol_editor::attrs`, `drawing_ui::attrs`).

use super::drawing_ui::{anchor_title, arrow_title, dim_title, junction_preview, line_type_title, paint_button, side_title, valign_title};
use super::potentials_ui::{class_values, color_field};
use super::symbol_editor::{field_kind_edit, picture_source_edit, point_edit};
use openecraft_core::fluid::PortKind;
use openecraft_core::geom::P;
use openecraft_core::graphics::{self, LineTypeDef};
use openecraft_core::model::arrangement::PropLanguages;
use openecraft_core::model::{DimEnd, DimKind, Junction, JunctionKind, LineEnd, TeeDir, VAnchor};
use openecraft_core::netlist::junctions;
use openecraft_core::potentials::{Palette, Source, WireProps};
use openecraft_core::render;
use openecraft_core::symbols::{Anchor, BlockAlign, Dash, FieldKind, LabelSide, PictureSource};
use openecraft_core::translation::Suggestion;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::ui_kit::{card, card_header, line_type_button, text_field, width_button};

/// A point of an element that has coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Start,
    End,
    Centre,
    Position,
}

/// An attribute with its value; the same attribute of two elements is the same variant.
#[derive(Clone, Debug, PartialEq)]
pub enum Attr {
    /// The coordinates of a point, each alone, so that several elements can be given one of them. [`coordinates`] shows
    /// them, X before Y.
    X(Spot, f32),
    Y(Spot, f32),
    Length(f32),
    Width(f32),
    Height(f32),
    Radius(f32),
    Closed(bool),
    Text(String),
    Field(FieldKind),
    Picture(PictureSource),
    TextSize(f32),
    /// The width of the letters to their usual width.
    TextWidth(f32),
    Align(Anchor),
    Angle(f32),
    /// Of an arc.
    StartAngle(f32),
    EndAngle(f32),
    RowStep(P),
    Flow(BlockAlign),
    Stroke(bool),
    Color(Option<[u8; 3]>),
    /// 0 is the normal line width of a symbol.
    LineWidth(f32),
    LineType(Dash),
    Fill(bool),
    FillColor(Option<[u8; 3]>),
    Internal(bool),
    Directions(u8),
    Side(Option<LabelSide>),
    Port(Option<PortKind>),
    // Only on pages.
    VAlign(VAnchor),
    /// 0: not wrapped.
    WrapWidth(f32),
    Bold(bool),
    Italic(bool),
    Underline(bool),
    Frame(bool),
    Background(bool),
    /// A line type of the project by its name; empty: the one of the layer.
    LineTypeName(String),
    /// 0: the length of the line type.
    PatternLength(f32),
    StartArrow(LineEnd),
    EndArrow(LineEnd),
    Layer(String),
    /// The languages of the project a text shows.
    Languages(PropLanguages),
    /// The side of the stem of a T-junction.
    Direction(TeeDir),
    /// How a connection symbol of one kind connects its wires, without its id and place ([`routing`]).
    Routing(Junction),
    Dot(bool),
    Mirror(bool),
    /// The text of the function of a symbol, which another symbol may hold.
    FunctionText(String),
    /// Colour codes; empty: the colour the wire gets from its potential.
    WireColor(String),
    CrossSection(String),
    WireType(String),
    Class(String),
    DimDirection(DimKind),
    /// A radius or a diameter: both have the same points.
    DimRound(DimKind),
    Scale(f32),
    Decimals(u8),
    Unit(String),
    /// Shown instead of the measured value.
    DimText(String),
    DimPrefix(String),
    DimSuffix(String),
    DimEnds(DimEnd),
    Distance(f32),
}

impl Attr {
    pub fn same(&self, other: &Attr) -> bool {
        match (self, other) {
            // The variants of two kinds of connection symbols mean different things.
            (Attr::Routing(a), Attr::Routing(b)) => a.kind == b.kind,
            (Attr::X(a, _), Attr::X(b, _)) | (Attr::Y(a, _), Attr::Y(b, _)) => a == b,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }
}

/// Shows `f` an attribute with the value of a field and takes over the value it leaves.
macro_rules! field {
    ($f:ident, $attr:ident, $value:expr) => {{
        let mut attr = Attr::$attr(Clone::clone(&$value));
        $f(&mut attr);
        if let Attr::$attr(v) = attr {
            if v != $value {
                $value = v;
            }
        }
    }};
}
pub(crate) use field;

pub fn collect(visit: impl FnOnce(&mut dyn FnMut(&mut Attr))) -> Vec<Attr> {
    let mut all = Vec::new();
    visit(&mut |attr| all.push(attr.clone()));
    all
}

/// The routing of `j` alone; the one of a T-junction is its variant, its direction is an attribute of its own.
pub fn routing(j: &Junction) -> Attr {
    let dir = if j.kind == JunctionKind::Tee { TeeDir::Down } else { j.dir };
    Attr::Routing(Junction { kind: j.kind, dir, variant: j.variant, ..Default::default() })
}

/// An attribute all elements of a selection have, with the value of the first.
#[derive(Clone, Debug, PartialEq)]
pub struct Shared {
    pub attr: Attr,
    /// The elements have different values.
    pub varies: bool,
}

/// The attributes that are in every one of the sets.
pub fn common(sets: impl IntoIterator<Item = Vec<Attr>>) -> Vec<Shared> {
    let mut sets = sets.into_iter();
    let mut all: Vec<Shared> = sets.next().unwrap_or_default().into_iter().map(|attr| Shared { attr, varies: false }).collect();
    for set in sets {
        all.retain_mut(|shared| {
            let other = set.iter().find(|a| a.same(&shared.attr));
            shared.varies |= other.is_some_and(|a| *a != shared.attr);
            other.is_some()
        });
        if all.is_empty() {
            break;
        }
    }
    all
}

/// The choice of one kind of the selected elements, `kinds` with how many there are of each: the panel then shows and
/// changes only these. None: all. It holds while the same elements stay selected.
pub fn kind_filter(ui: &mut egui::Ui, selection: &impl std::fmt::Debug, kinds: &[(String, usize)]) -> Option<String> {
    if kinds.len() < 2 {
        return None;
    }
    let (id, of) = (egui::Id::unique("property_kinds"), egui::Id::unique(format!("{selection:?}")));
    // Drawn in every pass while the selection lasts: after a gap the same elements were selected anew.
    let pass = ui.ctx().cumulative_pass_nr();
    let kept = ui.data(|d| d.get_temp::<(egui::Id, u64, String)>(id)).filter(|(was, last, _)| *was == of && pass <= last + 1).map(|(_, _, kind)| kind);
    let mut chosen = kept.filter(|kind| kinds.iter().any(|(k, _)| k == kind));
    let title = |kind: &str, n: usize| tr_fmt!("{} ({})", kind, n);
    let all = title(tr("All"), kinds.iter().map(|(_, n)| n).sum());
    let shown = chosen.as_ref().and_then(|kind| kinds.iter().find(|(k, _)| k == kind)).map_or_else(|| all.clone(), |(k, n)| title(k, *n));
    let menu = egui::ComboBox::from_id_salt("property_kinds").selected_text(shown).width(ui.available_width()).height(400.0);
    let menu = menu.show_ui(ui, |ui| {
        ui.selectable_value(&mut chosen, None, all);
        for (kind, n) in kinds {
            ui.selectable_value(&mut chosen, Some(kind.clone()), title(kind, *n));
        }
    });
    menu.response.on_hover_text(tr("Shows and changes only the selected elements of one kind"));
    ui.data_mut(|d| match &chosen {
        Some(kind) => _ = d.insert_temp(id, (of, pass, kind.clone())),
        None => d.remove::<(egui::Id, u64, String)>(id),
    });
    ui.add_space(6.0);
    chosen
}

/// What the rows of a page read of its project; the default is the one of a symbol.
#[derive(Default)]
pub struct Env<'a> {
    pub page: Option<PageEnv<'a>>,
}

impl Env<'_> {
    /// What a colour or a line width that an element does not set itself is called.
    fn default_name(&self) -> &'static str {
        if self.page.is_some() { tr("From the layer") } else { tr("Default") }
    }
}

pub struct PageEnv<'a> {
    pub layers: &'a [String],
    pub line_types: &'a [LineTypeDef],
    /// The width of a line that has none of its own.
    pub line_width: f32,
    /// The colour of the layer.
    pub color: Option<[u8; 3]>,
    pub prj: &'a crate::session::Prj,
    /// What the first wire gets where it has no value of its own.
    pub auto: WireProps,
    /// Why the function text cannot be changed now.
    pub held: Option<String>,
    /// The line of a dictionary taken for the function text.
    pub suggested: std::cell::RefCell<Option<Suggestion>>,
}

/// Shows `f` the coordinates of a point.
pub fn coordinates(spot: Spot, q: &mut P, f: &mut dyn FnMut(&mut Attr)) {
    for (v, attr) in [(&mut q.x, Attr::X as fn(Spot, f32) -> Attr), (&mut q.y, Attr::Y)] {
        let mut attr = attr(spot, *v);
        f(&mut attr);
        if let Attr::X(_, new) | Attr::Y(_, new) = attr {
            *v = new;
        }
    }
}

/// Gives the attributes it is shown the values of `values`.
pub fn take_from<'a>(values: &'a [Attr]) -> impl FnMut(&mut Attr) + 'a {
    move |attr| {
        if let Some(value) = values.iter().find(|v| v.same(attr)) {
            *attr = value.clone();
        }
    }
}

/// The cards of the panel, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Hash)]
enum Section {
    Geometry,
    Text,
    Paint,
    Connection,
}

impl Section {
    const ALL: [Section; 4] = [Section::Text, Section::Paint, Section::Connection, Section::Geometry];

    /// The heading over the attributes `of`.
    fn title(self, of: &[&Attr]) -> &'static str {
        let has = |test: fn(&Attr) -> bool| of.iter().any(|a| test(a));
        match self {
            Section::Geometry => tr("Geometry"),
            Section::Text => tr("Text"),
            Section::Paint if has(|a| matches!(a, Attr::Fill(_))) => tr("Fill and stroke"),
            Section::Paint if of.iter().all(|a| matches!(a, Attr::Layer(_))) => tr("Layer"),
            Section::Paint if has(|a| matches!(a, Attr::LineWidth(_))) => name(tr("Stroke:")),
            Section::Paint => tr("Colour"),
            Section::Connection if has(|a| matches!(a, Attr::WireColor(_) | Attr::CrossSection(_) | Attr::WireType(_) | Attr::Class(_))) => tr("Wire"),
            Section::Connection if has(|a| matches!(a, Attr::Dot(_) | Attr::Routing(_))) => tr("Routing"),
            Section::Connection => tr("Connection point"),
        }
    }

    /// The card of `attr`; the colour is the one of the text in a set of `texts`.
    fn of(attr: &Attr, texts: bool) -> Section {
        match attr {
            Attr::Angle(_) if !texts => Section::Geometry,
            Attr::Angle(_) => Section::Text,
            Attr::X(..) | Attr::Y(..) | Attr::StartAngle(_) | Attr::EndAngle(_) => Section::Geometry,
            Attr::Length(_) | Attr::Width(_) | Attr::Height(_) | Attr::Radius(_) | Attr::Closed(_) | Attr::Picture(_) => Section::Geometry,
            Attr::Text(_) | Attr::Field(_) | Attr::TextSize(_) | Attr::TextWidth(_) | Attr::Align(_) | Attr::RowStep(_) | Attr::Flow(_) => Section::Text,
            Attr::VAlign(_) | Attr::WrapWidth(_) | Attr::Bold(_) | Attr::Italic(_) | Attr::Underline(_) | Attr::Frame(_) | Attr::Background(_) => Section::Text,
            Attr::Color(_) | Attr::Layer(_) if texts => Section::Text,
            Attr::Stroke(_) | Attr::Color(_) | Attr::LineWidth(_) | Attr::LineType(_) | Attr::Fill(_) | Attr::FillColor(_) => Section::Paint,
            Attr::LineTypeName(_) | Attr::PatternLength(_) | Attr::StartArrow(_) | Attr::EndArrow(_) | Attr::Layer(_) => Section::Paint,
            Attr::Internal(_) | Attr::Directions(_) | Attr::Side(_) | Attr::Port(_) => Section::Connection,
            Attr::Direction(_) | Attr::Routing(_) | Attr::Dot(_) => Section::Connection,
            Attr::WireColor(_) | Attr::CrossSection(_) | Attr::WireType(_) | Attr::Class(_) => Section::Connection,
            Attr::FunctionText(_) | Attr::Languages(_) => Section::Text,
            Attr::Mirror(_) | Attr::DimDirection(_) | Attr::DimRound(_) | Attr::Scale(_) | Attr::Decimals(_) | Attr::Unit(_) | Attr::DimText(_) | Attr::DimPrefix(_) | Attr::DimSuffix(_) | Attr::DimEnds(_) | Attr::Distance(_) => Section::Geometry,
        }
    }
}

/// A label without the colon the catalog has it with ("Stroke" alone is the one of a cylinder, "Fill" a command).
fn name(label: &'static str) -> &'static str {
    label.trim_end_matches([':', '：', ' ', '\u{a0}'])
}

/// Draws the rows of the place of a selection.
pub type PlaceRows<'a> = Box<dyn FnOnce(&mut egui::Ui) + 'a>;

/// Draws a card for each section of the attributes and gives those chosen for the whole selection.
pub fn cards(ui: &mut egui::Ui, attrs: &mut [Shared], mut place: Option<PlaceRows<'_>>, env: &Env<'_>) -> Vec<Attr> {
    let switch = |test: fn(&Attr) -> Option<bool>| attrs.iter().find_map(|s| test(&s.attr).map(|on| (on, s.varies)));
    let fill = switch(|a| if let Attr::Fill(on) = a { Some(*on) } else { None });
    let stroke = switch(|a| if let Attr::Stroke(on) = a { Some(*on) } else { None });
    // Only a filled shape can be without its outline.
    let filled = fill == Some((true, false));
    let drawn = !(filled && stroke == Some((false, false)));
    let outline = attrs.iter().find_map(|s| if let Attr::Color(color) = s.attr { color } else { None });
    let paints = attrs.iter().any(|s| matches!(s.attr, Attr::FillColor(_)));
    let texts = attrs.iter().any(|s| matches!(s.attr, Attr::TextSize(_)));
    // A T-junction is shown in its direction when all have the same.
    let dir = attrs.iter().find_map(|s| if let Attr::Direction(dir) = s.attr { (!s.varies).then_some(dir) } else { None });
    let varies = |x: Option<(bool, bool)>| x.is_some_and(|(_, varies)| varies);
    let default = env.default_name();
    let mut chosen = Vec::new();
    for section in Section::ALL {
        let mut of: Vec<&mut Shared> = attrs.iter_mut().filter(|s| Section::of(&s.attr, texts) == section).collect();
        let place = if section == Section::Geometry { place.take() } else { None };
        if of.is_empty() && place.is_none() {
            continue;
        }
        card(ui, |ui| {
            card_header(ui, section.title(&of.iter().map(|s| &s.attr).collect::<Vec<_>>()));
            property_grid(ui, section, |ui| {
                if let Some(place) = place {
                    place(ui);
                }
                let mut rest = &mut of[..];
                while let Some((shared, after)) = std::mem::take(&mut rest).split_first_mut() {
                    rest = after;
                    let differs = shared.varies;
                    match &mut shared.attr {
                        // Both coordinates of a point in one row.
                        Attr::X(spot, x) => {
                            ui.label(match spot {
                                Spot::Start => tr("Start"),
                                Spot::End => tr("End"),
                                Spot::Centre => tr("Centre"),
                                Spot::Position => tr("Position"),
                            });
                            let spot = *spot;
                            ui.horizontal(|ui| {
                                if coordinate(ui, "x", x, differs) {
                                    chosen.push(Attr::X(spot, *x));
                                }
                                if let Some(Shared { attr: Attr::Y(_, y), varies }) = rest.first_mut().map(|s| &mut **s) {
                                    if coordinate(ui, "y", y, *varies) {
                                        chosen.push(Attr::Y(spot, *y));
                                    }
                                }
                            });
                            ui.end_row();
                        }
                        Attr::Y(..) => {}
                        Attr::Color(color) => {
                            ui.label(if paints { name(tr("Stroke:")) } else { tr("Colour") });
                            // Only a shape that can be filled can be without its outline.
                            let mut on = drawn;
                            let switch = (paints && stroke.is_some()).then_some(&mut on);
                            let locked = (!filled).then(|| tr("Choose a fill first: a shape without a fill needs its outline"));
                            let inherited = env.page.as_ref().and_then(|page| page.color);
                            // The colours of outlines that are not drawn do not matter.
                            let differs = varies(stroke) || drawn && differs;
                            if paint_button(ui, switch, locked, color, (inherited, default), differs) {
                                chosen.extend(stroke.map(|_| Attr::Stroke(on)));
                                if on {
                                    chosen.push(Attr::Color(*color));
                                }
                            }
                            ui.end_row();
                        }
                        Attr::FillColor(color) => {
                            ui.label(name(tr("Fill:")));
                            let mut on = fill.is_some_and(|(on, _)| on);
                            let differs = varies(fill) || on && differs;
                            let line = outline.or(env.page.as_ref().and_then(|page| page.color));
                            if ui.push_id("fill", |ui| paint_button(ui, Some(&mut on), None, color, (line, tr("As the line")), differs)).inner {
                                chosen.push(Attr::Fill(on));
                                if on {
                                    chosen.push(Attr::FillColor(*color));
                                }
                            }
                            ui.end_row();
                        }
                        // The menus of the colours switch these.
                        Attr::Stroke(_) => {}
                        Attr::Fill(_) if paints => {}
                        Attr::LineWidth(_) | Attr::LineType(_) if !drawn => {}
                        attr => {
                            let before = attr.clone();
                            // While the values differ only a choice counts, not what the row clears to show that.
                            if row(ui, attr, differs, dir, env) || !differs && *attr != before {
                                chosen.push(attr.clone());
                            }
                        }
                    }
                }
            });
        });
    }
    chosen
}

/// A number; while the selected elements have different ones, a field that takes one for all with Enter.
fn number(ui: &mut egui::Ui, v: &mut f32, varies: bool, range: std::ops::RangeInclusive<f32>, look: impl FnOnce(egui::DragValue<'_>) -> egui::DragValue<'_>) -> bool {
    if !varies {
        ui.add(look(egui::DragValue::new(v).range(range).clamp_existing_to_range(false)));
        return false;
    }
    let id = ui.next_auto_id().with("varies");
    let mut typed: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let field = ui.add(egui::TextEdit::singleline(&mut typed).hint_text(tr("(several)")).desired_width(60.0));
    let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let value = typed.trim().replace(',', ".").parse::<f32>().ok().filter(|n| entered && n.is_finite());
    if field.lost_focus() {
        typed.clear();
    }
    ui.data_mut(|d| d.insert_temp(id, typed));
    if let Some(n) = value {
        *v = n.clamp(*range.start(), *range.end());
    }
    value.is_some()
}

/// A coordinate in mm; gives whether it changed.
fn coordinate(ui: &mut egui::Ui, axis: &str, v: &mut f32, varies: bool) -> bool {
    let before = *v;
    if varies {
        ui.label(axis);
    }
    number(ui, v, varies, -1_000_000.0..=1_000_000.0, |d| d.speed(0.1).max_decimals(3).prefix(format!("{axis} "))) || *v != before
}

/// A line of text; what is typed first replaces different texts.
fn typed(ui: &mut egui::Ui, text: &mut String, varies: bool, hint: &str, width: f32) -> egui::Response {
    if varies {
        text.clear();
    }
    let field = text_field(ui, text, width).hint_text(if varies { tr("(several)") } else { hint });
    ui.add(field)
}

/// What an empty field of a wire shows: the value it gets, or `example`.
fn automatic(value: &str, source: &Source, example: &str, varies: bool) -> String {
    let hint = WireProps::hint(value, source);
    match (varies, hint.is_empty()) {
        (true, _) => tr("(several)").to_string(),
        (_, true) => example.to_string(),
        _ => hint,
    }
}

/// A menu of `options`.
fn choice<T: PartialEq>(ui: &mut egui::Ui, salt: &str, v: &mut T, varies: bool, options: impl IntoIterator<Item = T>, title: impl Fn(&T) -> String) -> bool {
    let mut chosen = false;
    let shown = if varies { tr("(several)").to_string() } else { title(v) };
    egui::ComboBox::from_id_salt(salt).selected_text(shown).show_ui(ui, |ui| {
        for option in options {
            if ui.selectable_label(!varies && *v == option, title(&option)).clicked() {
                *v = option;
                chosen = true;
            }
        }
    });
    chosen
}

/// A check box; one click switches it on while the selected elements differ.
fn check(ui: &mut egui::Ui, on: &mut bool, varies: bool, label: &str) -> egui::Response {
    if varies {
        *on = false;
    }
    let box_ = egui::Checkbox::new(on, label).indeterminate(varies);
    ui.add(box_)
}

/// The rows of a card: names on the left, values on the right.
pub fn property_grid<R>(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, rows: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Grid::new(("property_grid", id)).num_columns(2).min_col_width(96.0).spacing([8.0, 6.0]).striped(true).show(ui, rows).inner
}

/// The row of an attribute; gives whether a value was chosen where the selected elements have different ones.
fn row(ui: &mut egui::Ui, attr: &mut Attr, varies: bool, dir: Option<TeeDir>, env: &Env<'_>) -> bool {
    // Editors of several fields: the elements first get the same value, then it is edited.
    if varies && matches!(attr, Attr::Field(_) | Attr::Picture(_) | Attr::RowStep(_) | Attr::Directions(_)) {
        ui.label(match attr {
            Attr::Field(_) => tr("Shows"),
            Attr::Picture(_) => tr("Picture of"),
            Attr::RowStep(_) => tr("Row step"),
            _ => tr("Side contact directions"),
        });
        let same = ui.button(tr("(several)")).on_hover_text(tr("The selected elements have different values; a click gives all of them the value of the first")).clicked();
        ui.end_row();
        return same;
    }
    match attr {
        // These draw their label and end their row.
        Attr::Field(kind) => {
            field_kind_edit(ui, kind);
            return false;
        }
        Attr::Picture(source) => {
            picture_source_edit(ui, source);
            return false;
        }
        Attr::RowStep(step) => {
            point_edit(ui, tr("Row step"), step, 0.1);
            return false;
        }
        _ => {}
    }
    let label = ui.label(row_name(attr, env));
    if matches!(attr, Attr::Side(_)) {
        label.on_hover_text(tr("Side of the connection point designation that the automatic placement tries first; it turns with the symbol, and other texts or wires there still push the designation aside"));
    }
    let chosen = value(ui, attr, varies, dir, env);
    ui.end_row();
    chosen
}

/// The name of the row of an attribute.
fn row_name(attr: &Attr, env: &Env<'_>) -> &'static str {
    match attr {
        Attr::Length(_) => tr("Length"),
        Attr::Width(_) => tr("Width"),
        Attr::Height(_) => tr("Height"),
        Attr::Radius(_) => tr("Radius"),
        Attr::Closed(_) => tr("Closed shape"),
        Attr::Text(_) => tr("Text"),
        Attr::TextSize(_) => tr("Size"),
        Attr::TextWidth(_) => tr("Width factor"),
        Attr::Align(_) if env.page.is_some() => tr("Horizontal alignment"),
        Attr::Align(_) => tr("Alignment"),
        Attr::VAlign(_) => tr("Vertical alignment"),
        Attr::Angle(_) => tr("Angle"),
        Attr::StartAngle(_) => tr("Start angle"),
        Attr::EndAngle(_) => tr("End angle"),
        Attr::Flow(_) => tr("Flow alignment"),
        Attr::WrapWidth(_) => tr("Wrap width (mm)"),
        Attr::Bold(_) => tr("Bold"),
        Attr::Italic(_) => tr("Italic"),
        Attr::Underline(_) => tr("Underline"),
        Attr::Frame(_) => tr("Border"),
        Attr::Background(_) => tr("Background"),
        Attr::LineWidth(_) => tr("Line width"),
        Attr::LineType(_) | Attr::LineTypeName(_) => tr("Line type"),
        Attr::PatternLength(_) => tr("Pattern length"),
        Attr::StartArrow(_) => tr("Arrow at the start"),
        Attr::EndArrow(_) => tr("Arrow at the end"),
        Attr::Fill(_) => tr("Filled"),
        Attr::Languages(_) => tr("Languages"),
        Attr::Layer(_) => tr("Layer"),
        Attr::Internal(_) => tr("Internal bridge attachment"),
        Attr::Directions(_) => tr("Side contact directions"),
        Attr::Side(_) => tr("Designation side"),
        Attr::Port(_) => tr("Port function"),
        Attr::Direction(_) => tr("Direction"),
        Attr::Routing(_) => tr("Routing"),
        Attr::Dot(_) => tr("Representation"),
        Attr::Mirror(_) => tr("Mirror"),
        Attr::FunctionText(_) => tr("Function text"),
        Attr::WireColor(_) => tr("Colour"),
        Attr::CrossSection(_) => tr("Cross-section"),
        Attr::WireType(_) => tr("Wire type"),
        Attr::Class(_) => tr("Connection class"),
        Attr::DimDirection(_) => tr("Direction"),
        Attr::DimRound(_) => tr("Kind"),
        Attr::Scale(_) => tr("Scale"),
        Attr::Decimals(_) => tr("Decimals"),
        Attr::Unit(_) => tr("Unit"),
        Attr::DimText(_) => tr("Text"),
        Attr::DimPrefix(_) => tr("Prefix"),
        Attr::DimSuffix(_) => tr("Suffix"),
        Attr::DimEnds(_) => tr("Line ends"),
        Attr::Distance(_) => tr("Distance"),
        Attr::Field(_) | Attr::Picture(_) | Attr::RowStep(_) | Attr::Stroke(_) | Attr::Color(_) | Attr::FillColor(_) | Attr::X(..) | Attr::Y(..) => "",
    }
}

/// The value of an attribute to edit; gives whether one was chosen where the selected elements have different ones.
fn value(ui: &mut egui::Ui, attr: &mut Attr, varies: bool, dir: Option<TeeDir>, env: &Env<'_>) -> bool {
    match attr {
        Attr::Length(v) | Attr::Width(v) | Attr::Height(v) => number(ui, v, varies, 0.01..=if env.page.is_some() { 1_000_000.0 } else { 1000.0 }, |d| d.speed(0.1).suffix(" mm")),
        Attr::StartAngle(v) | Attr::EndAngle(v) => number(ui, v, varies, 0.0..=360.0, |d| d.speed(1.0).suffix(" °")),
        Attr::Radius(r) if env.page.is_some() => number(ui, r, varies, 0.01..=1_000_000.0, |d| d.speed(0.1).suffix(" mm")),
        Attr::Radius(r) => number(ui, r, varies, 0.1..=100.0, |d| d.speed(0.1)),
        Attr::Text(text) | Attr::WireType(text) => typed(ui, text, varies, "", 160.0).changed(),
        Attr::Unit(unit) => typed(ui, unit, varies, "mm", 60.0).changed(),
        Attr::DimText(text) => typed(ui, text, varies, tr("Measured"), 120.0).on_hover_text(tr("Shown instead of the measured value")).changed(),
        Attr::DimPrefix(text) | Attr::DimSuffix(text) => typed(ui, text, varies, "", 120.0).changed(),
        Attr::DimEnds(end) => choice(ui, "dimends", end, varies, DimEnd::ALL, |e| super::mounting_views_ui::line_end_title(*e).to_string()),
        Attr::FunctionText(_) | Attr::WireColor(_) | Attr::CrossSection(_) | Attr::Class(_) => wire_value(ui, attr, varies, env),
        Attr::DimRound(kind) => choice(ui, "dimround", kind, varies, [DimKind::Radius, DimKind::Diameter], |k| dim_title(*k).to_string()),
        Attr::DimDirection(kind) => choice(ui, "dimkind", kind, varies, [DimKind::Aligned, DimKind::Horizontal, DimKind::Vertical], |k| dim_title(*k).to_string()),
        Attr::Scale(scale) => {
            let part = ui.scope(|ui| number(ui, scale, varies, 0.001..=10000.0, |d| d.speed(0.1).prefix("× ")));
            part.response.on_hover_text(tr("Real length per millimetre on the page, e.g. 10 for a 1:10 drawing"));
            part.inner
        }
        Attr::Decimals(decimals) => {
            let mut n = f32::from(*decimals);
            let chosen = number(ui, &mut n, varies, 0.0..=4.0, |d| d.max_decimals(0));
            if n != f32::from(*decimals) {
                *decimals = n.round() as u8;
            }
            chosen
        }
        Attr::Distance(distance) => number(ui, distance, varies, -1000.0..=1000.0, |d| d.speed(0.5).suffix(" mm")),
        Attr::TextSize(size) => number(ui, size, varies, if env.page.is_some() { 1.0..=50.0 } else { 0.5..=20.0 }, |d| d.speed(0.1)),
        Attr::TextWidth(factor) => {
            let part = ui.scope(|ui| number(ui, factor, varies, openecraft_core::model::WIDTH_FACTOR, |d| d.speed(0.01).max_decimals(2)));
            part.response.on_hover_text(tr("Width of the letters to their usual width (0.8: narrow lettering)"));
            part.inner
        }
        Attr::WrapWidth(width) => {
            let part = ui.scope(|ui| number(ui, width, varies, 0.0..=400.0, |d| d.speed(1.0)));
            part.response.on_hover_text(tr("0: no wrapping"));
            part.inner
        }
        Attr::PatternLength(length) => {
            ui.horizontal(|ui| {
                let chosen = number(ui, length, varies, 0.0..=graphics::MAX_PATTERN, |d| d.speed(0.1).suffix(" mm"));
                if !varies && *length == 0.0 {
                    ui.weak(tr("of the line type"));
                }
                chosen
            })
            .inner
        }
        Attr::Angle(degrees) if env.page.is_some() => {
            ui.horizontal(|ui| {
                let mut chosen = number(ui, degrees, varies, 0.0..=359.9, |d| d.speed(1.0).suffix(" °"));
                for a in [0.0, 90.0, 180.0, 270.0] {
                    if ui.selectable_label(!varies && *degrees == a, format!("{a:.0}°")).clicked() {
                        *degrees = a;
                        chosen = true;
                    }
                }
                chosen
            })
            .inner
        }
        Attr::Angle(degrees) => number(ui, degrees, varies, -360.0..=360.0, |d| d),
        Attr::Align(anchor) => {
            ui.horizontal(|ui| {
                let mut chosen = false;
                for a in [Anchor::Left, Anchor::Center, Anchor::Right] {
                    if ui.selectable_label(!varies && *anchor == a, anchor_title(a)).clicked() {
                        *anchor = a;
                        chosen = true;
                    }
                }
                chosen
            })
            .inner
        }
        Attr::VAlign(v) => choice(ui, "valign", v, varies, [VAnchor::Top, VAnchor::Middle, VAnchor::Bottom], |v| valign_title(*v).to_string()),
        Attr::Flow(align) => {
            let title = |a: &BlockAlign| match a {
                BlockAlign::Start => tr("Start"),
                BlockAlign::Middle => tr("Centre"),
                BlockAlign::End => tr("End"),
            };
            choice(ui, "block_align", align, varies, [BlockAlign::Start, BlockAlign::Middle, BlockAlign::End], |a| title(a).to_string())
        }
        Attr::Background(on) => check(ui, on, varies, "").on_hover_text(tr("Covers what is behind the text")).changed(),
        Attr::Dot(on) => check(ui, on, varies, tr("Dot")).on_hover_text(tr("Drawn as a connection dot; the routing stays")).changed(),
        Attr::Closed(on) | Attr::Mirror(on) | Attr::Internal(on) | Attr::Bold(on) | Attr::Italic(on) | Attr::Underline(on) | Attr::Frame(on) | Attr::Fill(on) => check(ui, on, varies, "").changed(),
        Attr::LineType(dash) => {
            let table = graphics::builtin_line_types();
            let types = Dash::ALL.map(|t| (line_type_title(t.name()), table[t as usize].pattern.as_slice()));
            let mut at = *dash as usize;
            let chosen = line_type_button(ui, &mut at, &types, varies);
            if chosen {
                *dash = Dash::ALL[at];
            }
            chosen
        }
        Attr::LineTypeName(name) => line_type_name(ui, name, varies, env),
        Attr::LineWidth(width) => width_button(ui, width, (env.page.as_ref().map_or(render::SYMBOL_W, |page| page.line_width), env.default_name()), varies),
        Attr::StartArrow(end) => choice(ui, "arrow_start", end, varies, LineEnd::KNOWN, |e| arrow_title(*e).to_string()),
        Attr::EndArrow(end) => choice(ui, "arrow_end", end, varies, LineEnd::KNOWN, |e| arrow_title(*e).to_string()),
        Attr::Languages(languages) => language_choice(ui, languages, varies, env),
        Attr::Layer(layer) => {
            let names = env.page.as_ref().map_or(&[][..], |page| page.layers);
            choice(ui, "layer", layer, varies, names.iter().cloned(), |name| if name.is_empty() { tr("(default)").to_string() } else { name.clone() })
        }
        Attr::Direction(d) => choice(ui, "direction", d, varies, TeeDir::ALL, |d| junctions::side(*d).to_string()),
        Attr::Routing(j) => {
            let dir = if j.kind == JunctionKind::Tee { dir.unwrap_or(j.dir) } else { j.dir };
            let turned = Junction { dir, ..j.clone() };
            let mut chosen = false;
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    for preview in junctions::choices(&turned) {
                        let same = !varies && preview.links() == turned.links();
                        if junction_preview(ui, &preview, same).on_hover_text(junctions::describe(&preview)).clicked() {
                            let Attr::Routing(new) = routing(&preview) else { continue };
                            *j = new;
                            chosen = true;
                        }
                    }
                });
                ui.weak(if varies { tr("(several)").to_string() } else { junctions::describe(&turned) });
            });
            chosen
        }
        Attr::Directions(mask) => {
            ui.vertical(|ui| {
                for pair in [[(tr("Up"), 1), (tr("Right"), 2)], [(tr("Down"), 4), (tr("Left"), 8)]] {
                    ui.horizontal(|ui| {
                        for (title, bit) in pair {
                            let mut on = *mask & bit != 0;
                            if ui.checkbox(&mut on, title).changed() {
                                *mask ^= bit;
                            }
                        }
                    });
                }
            });
            false
        }
        Attr::Side(side) => {
            choice(ui, "pin_label_side", side, varies, std::iter::once(None).chain(LabelSide::ALL.into_iter().map(Some)), |s| side_title(*s).to_string())
        }
        Attr::Port(kind) => {
            let title = |k: &Option<PortKind>| k.map_or_else(|| tr("Automatic"), |k| k.title()).to_string();
            choice(ui, "port_function", kind, varies, std::iter::once(None).chain(PortKind::ALL.into_iter().map(Some)), title)
        }
        // [`cards`] draws the coordinates in pairs and the colours with their switches.
        Attr::Field(_) | Attr::Picture(_) | Attr::RowStep(_) | Attr::Stroke(_) | Attr::Color(_) | Attr::FillColor(_) | Attr::X(..) | Attr::Y(..) => false,
    }
}

/// The languages a text of a page is limited to.
fn language_choice(ui: &mut egui::Ui, languages: &mut PropLanguages, varies: bool, env: &Env<'_>) -> bool {
    let options = super::arrangement_ui::language_options(&env.page.as_ref().map(|page| page.prj.languages.all()).unwrap_or_default());
    let title = |l: &PropLanguages| options.iter().find(|o| o.0 == *l).map_or_else(String::new, |o| o.1.clone());
    choice(ui, "languages", languages, varies, options.iter().map(|o| o.0.clone()), title)
}

/// The line type of an object of a page, one of those of the project; the empty name is the one of the layer.
fn line_type_name(ui: &mut egui::Ui, name: &mut String, varies: bool, env: &Env<'_>) -> bool {
    let table = env.page.as_ref().map_or(&[][..], |page| page.line_types);
    let mut names = vec![String::new()];
    names.extend(graphics::line_type_names(table));
    // A name the project has no line type for stays shown.
    if !names.contains(name) {
        names.push(name.clone());
    }
    let title = |n: &str| if n.is_empty() { tr("From the layer").to_string() } else { line_type_title(n) };
    let types: Vec<(String, &[f32])> = names.iter().map(|n| (title(n), graphics::find_line_type(table, n).map_or(&[][..], |t| t.pattern.as_slice()))).collect();
    let mut at = names.iter().position(|n| n == name).unwrap_or(0);
    let chosen = line_type_button(ui, &mut at, &types, varies);
    if chosen {
        *name = names[at].clone();
    }
    chosen
}

/// The data of a wire, with what it takes from its potential and its class ([`value`]).
fn wire_value(ui: &mut egui::Ui, attr: &mut Attr, varies: bool, env: &Env<'_>) -> bool {
    match attr {
        Attr::FunctionText(text) => {
            let Some(page) = &env.page else { return false };
            if varies {
                text.clear();
            }
            let field = egui::TextEdit::multiline(text).desired_rows(2).desired_width(ui.available_width().max(140.0)).hint_text(if varies { tr("(several)") } else { "" });
            let r = ui.add_enabled(page.held.is_none(), field).on_disabled_hover_text(page.held.as_deref().unwrap_or_default());
            let taken = super::languages_ui::suggestion_popup(&r, page.prj, text);
            let chosen = r.changed() || taken.is_some();
            if let Some((new, suggestion)) = taken {
                *text = new;
                page.suggested.replace(Some(suggestion));
            }
            chosen
        }
        Attr::WireColor(color) => {
            let Some(page) = &env.page else { return false };
            if varies {
                color.clear();
            }
            ui.horizontal(|ui| {
                let hint = automatic(&page.auto.color, &page.auto.color_source, tr("e.g. BU, BK, GNYE"), varies);
                color_field(ui, Palette::of(page.prj), color, if varies { "" } else { &page.auto.color }, &hint, 120.0);
                let undo = ui.add_enabled_ui(varies || !color.is_empty(), |ui| icons::button(ui, Icon::Undo, tr("Automatic (from the potential definition)"))).inner.clicked();
                if undo {
                    color.clear();
                }
                undo || !color.is_empty()
            })
            .inner
                && varies
        }
        Attr::CrossSection(section) => {
            let Some(page) = &env.page else { return false };
            let hint = automatic(&page.auto.cross_section, &page.auto.cross_section_source, tr("e.g. 1.5 mm²"), varies);
            let field = typed(ui, section, varies, &hint, 120.0);
            let chosen = field.changed();
            if section.is_empty() {
                field.on_hover_text(hint);
            }
            chosen
        }
        Attr::Class(class) => {
            let classes = env.page.as_ref().map_or(&[][..], |page| &page.prj.connection_classes);
            let mut chosen = false;
            let shown = if varies { tr("(several)") } else if class.is_empty() { tr("(none)") } else { class.as_str() };
            let menu = egui::ComboBox::from_id_salt("connection_class").selected_text(shown).show_ui(ui, |ui| {
                if ui.selectable_label(!varies && class.is_empty(), tr("(none)")).clicked() {
                    class.clear();
                    chosen = true;
                }
                for c in classes {
                    if ui.selectable_label(!varies && *class == c.name, &c.name).on_hover_text(class_values(c)).clicked() {
                        class.clone_from(&c.name);
                        chosen = true;
                    }
                }
            });
            menu.response.on_hover_text(tr("Colour, cross-section and wire type where the wire has none (Connections › Connection classes)"));
            chosen
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests;
