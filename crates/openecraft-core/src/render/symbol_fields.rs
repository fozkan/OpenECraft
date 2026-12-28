//! The texts the graphics of a symbol write from its device ([`Prim::Field`]: the number and
//! strip tag of a terminal, the label of a lamp, …) at a placed symbol. The symbol definition
//! gives each its place and look, what is set at the placed symbol ([`UserDefined::texts`])
//! goes before that, setting by setting.

use super::*;
use crate::model::{TextPlace, TextSettings};
use std::borrow::Cow;

/// A field of the graphics of a placed symbol, as it is drawn.
#[derive(Clone, Debug)]
pub struct SymbolField {
    /// Its name among the settings of the placed symbol ([`UserDefined::texts`]).
    pub key: String,
    pub kind: FieldKind,
    /// The text; empty when the field shows none.
    pub text: String,
    /// Anchor of its first line on the page.
    pub pos: P,
    pub style: TextStyle,
    /// Place and look it has without the settings of [`UserDefined::texts`].
    pub given: (P, TextStyle),
    /// What is set at the placed symbol for it, with its place of [`placed_by_hand`].
    pub set: TextSettings,
    /// Its place is that of [`placed_by_hand`].
    pub by_hand: bool,
    /// A place of [`placed_by_hand`] is under the one of [`UserDefined::texts`].
    covers: bool,
}

impl SymbolField {
    /// Takes out of `set` what is as the symbol gives it anyway: that is not user defined.
    pub fn drop_given(&self, s: &SymbolInst, set: &mut TextSettings) {
        // Beside a placed tag block the tag stays where it is, also once the function text is gone.
        if self.covers || (self.key == TAG && !self.by_hand && s.tag_offset.is_some()) {
            return;
        }
        let (pos, style) = &self.given;
        let same = |a: f32, b: f32| (a - b).abs() < 1e-3;
        set.offset = set.offset.filter(|o| (s.pos + o.transform(s.rot, s.mirror)).dist(*pos) >= 1e-3);
        set.size = set.size.filter(|v| !same(*v, style.size));
        set.anchor = set.anchor.filter(|a| *a != style.h);
        set.angle = set.angle.filter(|a| !same((a - style.angle + 180.0).rem_euclid(360.0), 180.0));
        set.bold = set.bold.filter(|b| *b != style.bold);
        set.italic = set.italic.filter(|b| *b != style.italic);
    }
}

/// The name of a field in the settings of a placed symbol: its kind, from the second field of
/// a kind on with its number (`LABEL`, `LABEL#2`), so that a changed symbol keeps them.
pub(super) fn key(kind: FieldKind, before: usize) -> String {
    let name = field_name(kind);
    if before == 0 { name } else { format!("{name}#{}", before + 1) }
}

/// Names of the fields that [`SymbolInst::tag_offset`] and [`SymbolInst::label_place`] place.
pub const TAG: &str = "TAG";
pub const LABEL: &str = "LABEL";

/// From the top of a line of a tag block to its middle and to the next line, in text heights.
const LINE_MIDDLE: f32 = 0.675;
const LINE_STEP: f32 = 1.35;

/// The place [`SymbolInst::tag_offset`] or [`SymbolInst::label_place`] gives the field `key` of the
/// graphics of `s`, and its text height. `function_text`: that of its function. A tag block that
/// shows it is what `tag_offset` places; the tag then stays in its field.
fn placed_by_hand(def: &SymbolDef, s: &SymbolInst, function_text: &str, key: &str) -> Option<(TextSettings, f32)> {
    let kind = if key == TAG { FieldKind::Tag } else { FieldKind::Label };
    let place = match key {
        TAG if def.show_tag && !function_text.is_empty() && !def.has_function_text_field() => return None,
        TAG => TextPlace { offset: s.tag_offset?, anchor: Anchor::Left, angle: 0.0 },
        LABEL if def.func != Func::Interruption => s.label_place?,
        _ => return None,
    };
    let given = def.prims.iter().find_map(|q| match q {
        Prim::Field { kind: k, size, .. } if *k == kind => Some(*size),
        _ => None,
    })?;
    let size = s.user_defined.texts.get(key).and_then(|t| t.size).unwrap_or(given);
    let down = if key == TAG { size * LINE_MIDDLE } else { 0.0 };
    let offset = (place.offset + p(0.0, down)).untransform(s.rot, s.mirror);
    Some((TextSettings { offset: Some(offset), anchor: Some(place.anchor), angle: Some(place.angle), ..Default::default() }, size))
}

/// The place by hand of the field `key`, unless [`UserDefined::texts`] has one for it.
fn in_effect(def: &SymbolDef, s: &SymbolInst, function_text: &str, key: &str) -> Option<(TextSettings, f32)> {
    placed_by_hand(def, s, function_text, key).filter(|_| s.user_defined.texts.get(key).is_none_or(|t| t.offset.is_none()))
}

/// `s` with the places by hand of its tag and label among the settings of its fields: what its
/// graphics are drawn from. `function_text`: that of its function.
pub(super) fn with_places<'a>(def: &SymbolDef, s: &'a SymbolInst, function_text: &str) -> Cow<'a, SymbolInst> {
    let mut out = Cow::Borrowed(s);
    for key in [TAG, LABEL] {
        if let Some((hand, _)) = in_effect(def, s, function_text, key) {
            let t = out.to_mut().user_defined.texts.entry(key.into()).or_default();
            t.offset = hand.offset;
            t.anchor = t.anchor.or(hand.anchor);
            t.angle = t.angle.or(hand.angle);
        }
    }
    out
}

/// How far the lines of the tag block stay below [`SymbolInst::tag_offset`]: the height of the tag
/// where its field is placed there.
pub(super) fn below_tag(prj: &Project, def: &SymbolDef, s: &SymbolInst) -> f32 {
    if s.tag.is_empty() {
        return 0.0;
    }
    in_effect(def, s, &prj.function_of(s).function_text, TAG).map_or(0.0, |(_, size)| size * LINE_STEP)
}

/// Writes the settings `t` of `field` to `s`: a place given by hand where it was
/// ([`SymbolInst::tag_offset`], [`SymbolInst::label_place`]), the rest to [`UserDefined::texts`].
/// Without a place the field goes back to the one of its symbol.
pub(crate) fn write(s: &mut SymbolInst, field: &SymbolField, mut t: TextSettings) {
    if field.by_hand || field.covers && t.offset.is_none() {
        let at = t.offset.take().filter(|_| field.by_hand).map(|o| o.transform(s.rot, s.mirror));
        if field.key == TAG {
            let size = t.size.unwrap_or(field.given.1.size);
            s.tag_offset = at.map(|o| o - p(0.0, size * LINE_MIDDLE));
            t.anchor = t.anchor.filter(|a| *a != Anchor::Left);
            t.angle = t.angle.filter(|a| *a != 0.0);
        } else {
            s.label_place = at.map(|offset| TextPlace { offset, anchor: t.anchor.take().unwrap_or(Anchor::Left), angle: t.angle.take().unwrap_or(0.0) });
        }
    }
    if t == TextSettings::default() {
        s.user_defined.texts.remove(&field.key);
    } else {
        s.user_defined.texts.insert(field.key.clone(), t);
    }
}

/// Place and look of a text with the settings `set` of the placed symbol in place of those of
/// its symbol.
pub(super) fn user_defined(s: &SymbolInst, set: &TextSettings, pos: P, mut style: TextStyle) -> (P, TextStyle) {
    style.size = set.size.unwrap_or(style.size);
    style.h = set.anchor.unwrap_or(style.h);
    style.angle = set.angle.unwrap_or(style.angle);
    style.bold = set.bold.unwrap_or(style.bold);
    style.italic = set.italic.unwrap_or(style.italic);
    (set.offset.map_or(pos, |o| s.pos + o.transform(s.rot, s.mirror)), style)
}

/// Place and look the symbol gives a field at `s`.
pub(super) fn from_symbol(s: &SymbolInst, kind: FieldKind, pos: P, size: f32, anchor: Anchor, angle: Option<f32>, graphics: &dyn Fn() -> R) -> (P, TextStyle) {
    let plain = TextStyle::plain(size, anchor, VAnchor::Middle);
    let style = match angle {
        Some(a) if kind == FieldKind::FunctionText => symbol_text_style(s, plain, a),
        Some(a) => TextStyle { angle: (if s.mirror { 180. - a } else { a }) - 90. * s.rot as f32, ..plain },
        None => TextStyle { h: rotated_anchor(anchor, s, pos, graphics), ..plain },
    };
    (s.pos + pos.transform(s.rot, s.mirror), style)
}

/// Draws a text of the graphics with its place and look, line by line.
pub fn draw(d: &mut dyn Draw, (pos, style): (P, TextStyle), text: &str, ink: Ink) {
    for (i, line) in text.lines().enumerate() {
        d.styled_text(pos + text::rotate(p(0.0, i as f32 * style.size * text::LINE), style.angle), line, &style, ink);
    }
}

/// The fields of the graphics of the placed symbol `s` in the order of its symbol. The name of
/// an interruption point is none of them: it has a place of its own.
pub fn symbol_fields(prj: &Project, page_i: usize, def: &SymbolDef, s: &SymbolInst) -> Vec<SymbolField> {
    if s.size.is_some() || !def.prims.iter().any(|q| matches!(q, Prim::Field { .. })) {
        return Vec::new();
    }
    let page = &prj.pages[page_i];
    let tag = if hides_tag(prj, page_i, def, s) { String::new() } else { structure::relative_at(page, s.pos, &s.tag) };
    let mut shown = with_function_texts(prj, s, tag);
    for pin in def.pins.iter().skip(shown.pins.len()) {
        shown.pins.push(pin.label.into());
    }
    let function_text = &prj.function_of(s).function_text;
    let placed = with_places(def, &shown, function_text);
    let potential = potential::label_at(def, s);
    let mut out: Vec<SymbolField> = Vec::new();
    for prim in def.prims.iter() {
        let Prim::Field { kind, pos, size, anchor, angle } = prim else { continue };
        if *kind == FieldKind::Label && def.func == Func::Interruption {
            continue;
        }
        let key = key(*kind, out.iter().filter(|f| field_name(f.kind) == field_name(*kind)).count());
        let hand = placed_by_hand(def, s, function_text, &key);
        let by_hand = in_effect(def, s, function_text, &key).is_some();
        let symbol = match potential {
            Some((q, h, size)) if *kind == FieldKind::Label => (q, TextStyle::plain(size, h, VAnchor::Middle)),
            _ => from_symbol(s, *kind, *pos, *size, *anchor, *angle, &|| crate::symbols::bounds_of(&def.prims, std::iter::empty())),
        };
        let given = match &hand {
            Some((hand, _)) if by_hand => user_defined(s, hand, symbol.0, symbol.1),
            _ => symbol,
        };
        let set = placed.user_defined.texts.get(&key).cloned().unwrap_or_default();
        let (pos, style) = user_defined(s, &set, symbol.0, symbol.1);
        out.push(SymbolField { key, kind: *kind, text: field_text(&shown, *kind, Some(&prj.structures.notation)), pos, style, given, set, by_hand, covers: hand.is_some() && !by_hand });
    }
    out
}
