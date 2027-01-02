//! The connection preview (roadmap F16.2): thin lines from what is moved or placed to the devices it is connected with.

use super::pairs_ui::Seen3d;
use super::{PanelUi, Tool, WIRE_COLOR};
use egui::{Painter, Pos2, Stroke};
use openecraft_core::analysis::Analysis;
use openecraft_core::geom::P;
use openecraft_core::model::Project;
use openecraft_core::panel::partners::{partners, Partner};
use openecraft_core::panel::{self, Enclosure, PanelItem};
use std::collections::HashMap;

/// What the partners were searched for (the analysis, the enclosure, what moves) and those found.
pub(super) struct Links {
    of: (u64, usize, Vec<(u64, String)>),
    found: Vec<Partner>,
}

fn line(painter: &Painter, from: Pos2, to: Pos2) {
    painter.line_segment([from, to], Stroke::new(1.0, WIRE_COLOR));
    painter.circle_filled(to, 2.5, WIRE_COLOR);
}

impl PanelUi {
    /// The partners of the items `held` and which of them each belongs to. Searched when a move or a placing begins and
    /// again only for a new analysis.
    fn links(&self, prj: &Project, an: &Analysis, ei: usize, held: &[PanelItem]) -> Vec<(usize, Partner)> {
        if !self.show_links || held.is_empty() {
            self.links.take();
            return Vec::new();
        }
        // Of a row all devices, also those without room where the pointer is.
        let (new, moving) = match &self.tool {
            Tool::PlaceDevice(tag) => (true, vec![(0, tag.clone())]),
            Tool::PlaceRow(tags) => (true, tags.iter().map(|t| (0, t.clone())).collect()),
            _ => (false, held.iter().map(|it| (it.id, it.tag.clone())).collect::<Vec<_>>()),
        };
        let of = (an.id, ei, moving);
        let mut kept = self.links.borrow_mut();
        if kept.as_ref().is_none_or(|l| l.of != of) {
            let found = partners(prj, &an.connections, ei, &of.2);
            *kept = Some(Links { of, found });
        }
        let Some(Links { of: (_, _, moving), found }) = &*kept else { return Vec::new() };
        let at: HashMap<(u64, &str), usize> = held.iter().enumerate().map(|(k, it)| ((if new { 0 } else { it.id }, it.tag.as_str()), k)).collect();
        found.iter().filter_map(|q| Some((*at.get(&(moving[q.of].0, moving[q.of].1.as_str()))?, *q))).collect()
    }

    /// In the front view: `placing` are the devices that hang on the pointer, without them the items dragged are meant.
    pub(super) fn draw_links_2d(&self, painter: &Painter, prj: &Project, an: &Analysis, ei: usize, placing: Vec<PanelItem>, to_screen: &dyn Fn(P) -> Pos2) {
        if !self.show_links {
            return;
        }
        let held = match self.drag.as_ref().filter(|d| placing.is_empty() && d.resize.is_none()) {
            Some(drag) => drag.items(&prj.layout.enclosures[ei]),
            None => placing,
        };
        for (k, q) in self.links(prj, an, ei, &held) {
            if q.face == self.face && held[k].face == self.face {
                line(painter, to_screen(held[k].center()), to_screen(q.at));
            }
        }
    }

    /// In the 3D view, `held` as they stand in `e`, the enclosure with them moved.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_links_3d(&self, painter: &Painter, prj: &Project, an: &Analysis, ei: usize, e: &Enclosure, held: &[PanelItem], seen: &Seen3d) {
        let screen = |q: [f32; 3]| (seen.screen)(seen.pose.apply([q[0], e.height - q[1], q[2]])).map(|s| s.0);
        for (k, q) in self.links(prj, an, ei, held) {
            let (lo, hi) = panel::item_box(e, &held[k]);
            let from = screen([0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0));
            if let (Some(from), Some(to)) = (from, screen(q.middle).filter(|_| self.in_place_3d(e, q.face))) {
                line(painter, from, to);
            }
        }
    }
}

#[cfg(test)]
mod tests;
