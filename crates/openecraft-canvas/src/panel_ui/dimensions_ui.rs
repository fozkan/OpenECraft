//! Dimensions in the front view of the panel layout ([`openecraft_core::panel::dimensions`]):
//! the tools that draw them (two points, then the place of the line), selecting, moving
//! ([`super::grips_ui`]) and deleting one, and its properties.

use super::PanelUi;
use crate::editor::{EguiDraw, Palette};
use egui::{PointerButton, Pos2, Rect, RichText, Stroke};
use openecraft_core::engine::CopyOnWrite;
use openecraft_core::geom::{p, P};
use openecraft_core::graphics;
use openecraft_core::model::{DimKind, Dimension, Project};
use openecraft_core::model::panel::DimensionEnd;
use openecraft_core::panel::{self, dimensions, EnclosureExt, LayoutDimension, LayoutUnits};
use openecraft_core::render::{self, Ink, LayoutDimensionLook};
use openecraft_i18n::tr;
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::ui_kit;

/// How near (points on the screen) an end has to be to a point to snap to it.
const SNAP: f32 = 10.0;
/// Height of the capitals of a dimension on the screen, points; on a page it is 2.5 mm.
const TEXT: f32 = 8.0;

/// Where the ends and the line of a dimension are taken.
pub(super) fn grips(d: &Dimension) -> [P; 3] {
    let line = graphics::dim_geom(d).line;
    [d.a, d.b, (line.0 + line.1) * 0.5]
}

fn title(kind: DimKind) -> &'static str {
    match kind {
        DimKind::Horizontal => tr("Horizontal"),
        DimKind::Vertical => tr("Vertical"),
        // The layout measures distances only.
        _ => tr("Aligned"),
    }
}

/// The offset of the line of a dimension through `q`, in whole millimetres.
fn offset_through(d: &Dimension, q: P) -> f32 {
    graphics::dim_offset_through(d, q).round()
}

/// The choice of the units the layout is shown in.
pub(super) fn units_choice(ui: &mut egui::Ui, units: &mut LayoutUnits) {
    ui.horizontal(|ui| {
        ui.label(tr("Units of the layout"));
        egui::ComboBox::from_id_salt("layout_units").selected_text(units.title()).show_ui(ui, |ui| {
            for u in LayoutUnits::ALL {
                ui.selectable_value(units, u, u.title());
            }
        });
    })
    .response
    .on_hover_text(tr("Units of the dimensions and of the sizes shown in the 2D views and on mounting layout pages, for all enclosures; sizes are entered in mm"));
}

impl PanelUi {
    /// How many times larger than on a page a dimension is drawn.
    fn dimension_size(&self) -> f32 {
        TEXT / (render::DIMENSION_TEXT * self.zoom)
    }

    /// The selected dimension as it is drawn, when it is on the face shown.
    pub(super) fn dimension_selected(&self, prj: &Project, ei: usize) -> Option<Dimension> {
        let id = self.selected_dimension?;
        let e = prj.layout.enclosures.get(ei)?;
        e.face_dimensions.iter().find(|d| d.id == id && d.face == self.face).map(|d| dimensions::drawn(prj, e, d))
    }

    /// The dimension at `q` of the face shown, the one drawn last first.
    pub(super) fn dimension_at(&self, prj: &Project, ei: usize, q: P) -> Option<u64> {
        let e = &prj.layout.enclosures[ei];
        let size = self.dimension_size();
        e.face_dimensions.iter().rev().find(|d| d.face == self.face && graphics::dim_hit_sized(&dimensions::drawn(prj, e, d), q, 5.0 / self.zoom, size)).map(|d| d.id)
    }

    fn dimension_end(&self, prj: &Project, ei: usize, q: P) -> DimensionEnd {
        dimensions::end_at(&prj.parts, &prj.layout.enclosures[ei], self.face, &|i| !self.hidden(i), q, SNAP / self.zoom)
    }

    /// The dimension the tool draws with the pointer at `q`; complete with its two points set.
    fn dimension_drawn(&self, prj: &Project, ei: usize, kind: DimKind, q: P) -> Option<LayoutDimension> {
        let e = &prj.layout.enclosures[ei];
        let (a, b) = match self.dimension_ends.as_slice() {
            [a] => (a.clone(), self.dimension_end(prj, ei, q)),
            [a, b] => (a.clone(), b.clone()),
            _ => return None,
        };
        let mut d = LayoutDimension { face: self.face, kind, a, b, ..Default::default() };
        if self.dimension_ends.len() == 2 {
            d.offset = offset_through(&dimensions::drawn(prj, e, &d), q);
        }
        Some(d)
    }

    /// A click with a dimension tool at `q` of the face shown.
    pub(super) fn dimension_click(&mut self, prj: &mut CopyOnWrite<'_>, ei: usize, kind: DimKind, q: P) {
        if self.dimension_ends.len() < 2 {
            let end = self.dimension_end(prj, ei, q);
            // Two points without a distance in the direction measured are no dimension.
            let nothing = self.dimension_ends.first().is_some_and(|a| graphics::dim_length(&Dimension { kind, a: a.at, b: end.at, ..Default::default() }).abs() < 0.05);
            if !nothing {
                self.dimension_ends.push(end);
            }
            return;
        }
        let Some(mut d) = self.dimension_drawn(prj, ei, kind, q) else { return };
        let prj = prj.write();
        d.id = prj.new_id();
        prj.layout.enclosures[ei].face_dimensions.push(d);
        self.dimension_ends.clear();
    }

    /// A click on a dimension selects it; true where it did.
    pub(super) fn pick_dimension(&mut self, resp: &egui::Response, prj: &Project, ei: usize, rect: Rect) -> bool {
        if !resp.clicked_by(PointerButton::Primary) {
            return false;
        }
        let (to_face, _) = self.face_transforms(prj, ei, rect);
        let hit = resp.interact_pointer_pos().and_then(|s| self.dimension_at(prj, ei, to_face(s)));
        if hit.is_some() {
            self.deselect();
        }
        self.selected_dimension = hit;
        hit.is_some()
    }

    /// Moves an end (0, 1) or the line of a dimension to `q`.
    pub(super) fn drag_dimension(&mut self, prj: &mut CopyOnWrite<'_>, ei: usize, id: u64, point: usize, q: P) {
        let e = &prj.layout.enclosures[ei];
        let Some(old) = e.face_dimensions.iter().find(|d| d.id == id) else { return };
        let mut new = old.clone();
        match point {
            0 => {
                // The line stays where it is: rounded in every frame it would creep.
                let line = grips(&dimensions::drawn(prj, e, old))[2];
                new.a = self.dimension_end(prj, ei, q);
                new.offset = graphics::dim_offset_through(&dimensions::drawn(prj, e, &new), line);
            }
            1 => new.b = self.dimension_end(prj, ei, q),
            _ => new.offset = offset_through(&dimensions::drawn(prj, e, old), q),
        }
        self.status = dimensions::drawn(prj, e, &new).text;
        if new != *old {
            if let Some(d) = prj.write().layout.enclosures[ei].face_dimensions.iter_mut().find(|d| d.id == id) {
                *d = new;
            }
        }
    }

    pub(super) fn delete_dimension(&mut self, prj: &mut Project, ei: usize) {
        if let Some(id) = self.selected_dimension.take() {
            prj.layout.enclosures[ei].face_dimensions.retain(|d| d.id != id);
        }
    }

    /// The dimensions of the face shown and, with a dimension tool, the one being drawn and the
    /// point the pointer snaps to; its length.
    pub(super) fn draw_dimensions_2d(&self, painter: &egui::Painter, pal: &Palette, prj: &Project, ei: usize, rect: Rect, pointer: Option<P>) -> Option<String> {
        let e = &prj.layout.enclosures[ei];
        let mirror = self.mirror(e);
        let (origin, offset) = (rect.min + self.offset, e.face_offset(self.face));
        let look = LayoutDimensionLook { size: self.dimension_size(), mirrored: mirror.is_some() };
        let mut g = EguiDraw { painter, origin, zoom: self.zoom, pal, force: None, mirror, textures: None, links: Vec::new() };
        for d in e.face_dimensions.iter().filter(|d| d.face == self.face) {
            let ink = if self.selected_dimension == Some(d.id) { Ink::Selected } else { Ink::Line };
            render::draw_layout_dimension(&mut g, &dimensions::drawn(prj, e, d), offset, 1.0, look, ink);
        }
        let (super::Tool::Dimension(kind), Some(q)) = (&self.tool, pointer) else { return None };
        let preview = self.dimension_drawn(prj, ei, *kind, q).map(|d| dimensions::drawn(prj, e, &d));
        if let Some(d) = &preview {
            render::draw_layout_dimension(&mut g, d, offset, 1.0, look, Ink::Ghost);
        }
        if self.dimension_ends.len() < 2 {
            let end = self.dimension_end(prj, ei, q);
            let (_, to_screen) = self.face_transforms(prj, ei, rect);
            let at: Pos2 = to_screen(end.at);
            let snapped = end.at != p(panel::snap(q.x), panel::snap(q.y)) || end.on.is_some();
            let color = if snapped { pal.selected } else { pal.ghost };
            painter.rect_stroke(Rect::from_center_size(at, egui::Vec2::splat(9.0)), 0.0, Stroke::new(1.5, color), egui::StrokeKind::Middle);
        }
        preview.map(|d| d.text)
    }

    /// The properties of the selected dimension; false without one.
    pub(super) fn dimension_properties(&mut self, ui: &mut egui::Ui, prj: &mut Project, ei: usize) -> bool {
        let Some(shown) = self.dimension_selected(prj, ei) else { return false };
        let mut delete = false;
        ui_kit::card(ui, |ui| {
            ui.label(RichText::new(tr("Dimension")).strong());
            let Some(d) = prj.layout.enclosures[ei].face_dimensions.iter_mut().find(|d| d.id == shown.id) else { return };
            egui::Grid::new("pdimension").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                ui.label(tr("Length"));
                ui.label(&shown.text);
                ui.end_row();
                ui.label(tr("Direction"));
                ui.horizontal(|ui| {
                    for kind in [DimKind::Aligned, DimKind::Horizontal, DimKind::Vertical] {
                        ui.selectable_value(&mut d.kind, kind, title(kind));
                    }
                });
                ui.end_row();
                ui.label(tr("Distance of the line"));
                ui.add(egui::DragValue::new(&mut d.offset).speed(1.0).suffix(" mm"));
                ui.end_row();
            });
            units_choice(ui, &mut prj.layout.units);
            delete = icons::text_button(ui, Icon::Delete, tr("Delete")).clicked();
        });
        if delete {
            self.delete_dimension(prj, ei);
        }
        true
    }
}

#[cfg(test)]
mod tests;
