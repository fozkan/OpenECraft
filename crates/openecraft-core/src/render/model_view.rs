//! 3D model view pages: enclosures (or their line-ups) with their parts in parallel
//! projections (front, back, sides, top, bottom or isometric), placed automatically or
//! arranged freely with per-view scale, grouping, cropping, detail views, section planes,
//! exploded views, overall and custom 2D dimensions, legacy 3D hand dimensions, and
//! projected 3D device tags with a numbered tag legend.

use super::model_dims;
use super::model_views::{self, cached_view, flat, placed_model_numbers, view_enclosure, view_part, visible_items_cached, CachedView, Titles};
use super::*;
use crate::model::ViewPlace;
use crate::modelview::length;

/// How far a legacy 3D hand dimension line stands off the points it measures.
const HAND_DIM_OFFSET: f32 = 6.0;

pub(super) fn draw_page(d: &mut dyn Draw, prj: &Project, id: u64, page_i: usize, frame: &crate::frame::PlotFrame) {
    let a = frame.area();
    let page = &prj.pages[page_i];
    if page.model.placed.is_empty() && !prj.layout.enclosures.iter().any(|e| e.id == id) {
        let msg = tr("Enclosure not found - choose another one in the page properties");
        d.text(a.min + p(15.0, 25.0), msg, 4.0, Anchor::Left, VAnchor::Middle, Ink::Error);
        return;
    }
    let raw_views = model_views::model_views(prj, page_i);
    if raw_views.is_empty() {
        d.text(a.min + p(15.0, 25.0), tr("Nothing to show in this model view"), 4.0, Anchor::Left, VAnchor::Middle, Ink::Text);
        return;
    }
    let views: Vec<ViewPlace> = raw_views.iter().map(|v| page.model.defaults.applied_model(v)).collect();
    let shown: Vec<(usize, &ViewPlace, &Enclosure)> = views
        .iter()
        .enumerate()
        .filter_map(|(i, v)| Some((i, v, view_enclosure(prj, page.kind, v)?)))
        .collect();
    let one_scale = views.iter().all(|v| (v.scale_value() - views[0].scale_value()).abs() < 1e-4);
    let titles = Titles::of_page(prj, page, &views);
    let (numbers, legend) = placed_model_numbers(prj, page, &views);
    if !legend.is_empty() {
        let (at, rows, columns) = legend_place(page, frame, legend.len());
        draw_tag_legend(d, &legend, at, rows, columns);
    }
    for v in views.iter().filter(|v| view_enclosure(prj, page.kind, v).is_none()) {
        let at = v.at_value();
        d.text(a.min + p(at[0], at[1]), tr("Enclosure not found"), 3.0, Anchor::Center, VAnchor::Middle, Ink::Error);
    }
    let mut drew_any = false;
    for &(i, v, e) in &shown {
        let cached = cached_view(prj, e, v);
        let full = cached.full;
        if !full.is_valid() {
            continue;
        }
        drew_any = true;
        let part = view_part(full, v);
        let k = 1.0 / v.scale_value();
        let (w, h) = (part.width() * k, part.height() * k);
        let at = v.at_value();
        let o = a.min + p(at[0] - w / 2.0, at[1] - h / 2.0);
        let placed = model_dims::Placed::new(prj, raw_views[i].clone(), v.clone(), e, &cached, o, &titles);
        let title = titles.title(e, v);
        if !title.is_empty() {
            let fitted = (3.0 * (w - 2.0) / text_width(&title, 3.0)).clamp(1.8, 3.0);
            let size = v.title_height.filter(|h| *h > 0.0).unwrap_or(fitted);
            d.text(p(o.x + w / 2.0, o.y - 3.0), &title, size, Anchor::Center, VAnchor::Bottom, v.title_color.map_or(Ink::Text, Ink::Color));
        }
        if !v.title_below.is_empty() {
            d.text(
                p(o.x + w / 2.0, o.y + h + placed.room_below().max(1.0) + 2.0),
                &titles.fill(&v.title_below, e, v),
                v.below_height.unwrap_or(crate::model::MountingDefaults::BELOW_HEIGHT),
                Anchor::Center,
                VAnchor::Top,
                v.title_color.map_or(Ink::Text, Ink::Color),
            );
        }
        let window = v.region.map(|_| R::from_points(o, o + p(w, h)));
        let tags = PageTags { window, ..PageTags::of_model_view(v, &numbers) };
        let details: Vec<&ViewPlace> = shown
            .iter()
            .filter(|(_, x, of)| of.id == e.id && x.dir == v.dir && v.detail.is_empty() && !x.detail.is_empty() && x.region.is_some())
            .map(|(_, x, _)| *x)
            .collect();
        let draw_body = |d: &mut dyn Draw, origin: P| {
            draw_solids(d, &cached, origin, k);
            draw_device_tags(d, prj, &cached, v, part, origin, k, &tags);
            if !v.hide_plates && !v.hide_devices && v.dir != crate::model::ViewDir::DoorInside {
                draw_model_legend_plates(d, prj, &cached, v, part, origin, k, v.plate_height.unwrap_or(LEGEND_TEXT));
            }
            for detail in &details {
                let r = view_part(full, detail);
                let (da, db) = (origin + r.min * k, origin + r.max * k);
                draw_dashed_rect(d, da, db, 0.35, Ink::Line);
                draw_tag_label(d, da + p(3.0, 3.0), &detail.detail, 3.0, Ink::Text);
            }
        };
        if v.region.is_some() {
            let to = o + p(w, h);
            draw_body(&mut Window { d, r: R::from_points(o, to) }, o - part.min * k);
            draw_dashed_rect(d, o, to, 0.25, Ink::Frame);
        } else {
            draw_body(d, o);
        }
        if i == 0 && !page.model.dimensions.is_empty() {
            let origin = o - part.min * k;
            let place = |q: [f32; 3]| origin + (flat(v.dir, q) - full.min) * k;
            for dim in &page.model.dimensions {
                draw_hand_dimension(d, place(dim.a), place(dim.b), length(dim));
            }
        }
        for (_, dim) in placed.dims() {
            model_dims::draw(d, &placed, &dim);
        }
    }
    if !drew_any {
        d.text(a.min + p(15.0, 25.0), tr("Nothing to show in this model view"), 4.0, Anchor::Left, VAnchor::Middle, Ink::Text);
        return;
    }
    if page.hide_enclosure_info {
        return;
    }
    let mut listed = Vec::new();
    let mut names = Vec::new();
    for &(_, v, e) in &shown {
        let encs: Vec<&Enclosure> = match prj.layout.enclosures.iter().position(|x| x.id == e.id).filter(|_| v.lineup) {
            Some(ei) => crate::panel::lineup_of(&prj.layout, ei).into_iter().map(|idx| &prj.layout.enclosures[idx]).collect(),
            None => vec![e],
        };
        for enc in encs {
            if !listed.contains(&enc.id) {
                listed.push(enc.id);
                names.push(enc.name.as_str());
            }
        }
    }
    let caption = if one_scale && !page.hide_scale {
        format!("{} (1:{})", names.join(", "), views[0].scale_value())
    } else {
        names.join(", ")
    };
    d.text(p(a.min.x + 8.0, a.max.y - 7.0), &caption, 3.0, Anchor::Left, VAnchor::Middle, Ink::Text);
}

/// Renders the pre-sorted, pre-lit faces (with sharp feature-edge outlines), open-front
/// enclosure frames and section cut edges of a cached 3D view; `origin` is view-local `(0, 0)`
/// on the page.
fn draw_solids(d: &mut dyn Draw, cached: &CachedView, origin: P, k: f32) {
    let place = |q: P| origin + q * k;
    for &(pts, color, edges) in &cached.faces {
        let q = pts.map(place);
        d.poly(&q, true, 0.05, Ink::Color(color), true);
        if edges != 0 {
            let line_color = Ink::Color(color.map(|c| (c as f32 * 0.50) as u8));
            let w = if (edges & 0b1000) != 0 { 0.16 } else { 0.11 };
            for i in 0..3 {
                if (edges & (1 << i)) != 0 {
                    d.line(q[i], q[(i + 1) % 3], w, line_color, false);
                }
            }
        }
    }
    for &[a, b] in &cached.outlines {
        d.line(place(a), place(b), 0.18, Ink::Color([95, 100, 108]), false);
    }
    for &[a, b] in &cached.cuts {
        d.line(place(a), place(b), 0.35, Ink::Line, false);
    }
}

/// Draws projected 3D device tags (or numbered tags linking to the page legend) and accessory labels
/// on visible items.
#[allow(clippy::too_many_arguments)]
fn draw_device_tags(d: &mut dyn Draw, prj: &Project, cached: &CachedView, v: &ViewPlace, part: R, origin: P, k: f32, tags: &PageTags) {
    if tags.hide_tags || tags.hide_devices {
        return;
    }
    let bg = tags.tag_background;
    for dev in visible_items_cached(prj, cached, v, part, true) {
        let on_page = (dev.rect.width() * k, dev.rect.height() * k);
        if on_page.0 < 1.0 && on_page.1 < 1.0 {
            continue;
        }
        if dev.item.kind == ItemKind::Accessory {
            let text = dev.item.part.trim_start_matches("GEN.");
            let size = (dev.rect.width().min(dev.rect.height()) * 0.18).clamp(2.0, 7.0) * k;
            let centre = origin + dev.rect.center() * k;
            if bg {
                draw_tag_label(d, centre, text, size.max(1.3), Ink::Text);
            } else {
                d.text(centre, text, size.max(1.3), Anchor::Center, VAnchor::Middle, Ink::Text);
            }
            continue;
        }
        let wanted = tags.size((dev.rect.width().min(dev.rect.height()) * 0.22).clamp(3.0, 9.0) * k * 0.8);
        let tag = tags.text(prj, dev.enclosure, dev.item);
        let fits = tags.numbers.and_then(|_| tags.placed(&tag, wanted, on_page));
        let number = tags.numbers.and_then(|n| n.get(&dev.item.id)).copied().filter(|_| fits.is_none());
        let text = number.map_or(tag, |n| n.number.to_string());
        let (size, angle) = if tags.fit { tags.fitted(&text, wanted, on_page) } else { fits.unwrap_or((wanted, 0.0)) };
        let mut centre = origin + dev.rect.center() * k;
        if let Some(n) = number {
            let lift = (n.rank % 3) as f32 * size * 1.4 - size * 1.4;
            if text_width(&text, size) + size * 0.4 > on_page.0 && lift.abs() + size * 0.7 <= on_page.1 / 2.0 {
                centre.y += lift;
            }
        }
        if let Some(r) = tags.window {
            let (long, high) = (text_width(&text, size) / 2.0 + size * 0.3, size * 0.65);
            let (hw, hh) = if angle == 0.0 { (long, high) } else { (high, long) };
            let clamp_in = |val: f32, half: f32, lo: f32, hi: f32| if hi - lo > 2.0 * half { val.clamp(lo + half, hi - half) } else { (lo + hi) / 2.0 };
            centre = p(clamp_in(centre.x, hw, r.min.x, r.max.x), clamp_in(centre.y, hh, r.min.y, r.max.y));
        }
        if angle == 0.0 {
            if bg {
                draw_tag_label(d, centre, &text, size, Ink::Text);
            } else {
                d.text(centre, &text, size, Anchor::Center, VAnchor::Middle, Ink::Text);
            }
        } else {
            let style = TextStyle { angle, ..TextStyle::plain(size, Anchor::Center, VAnchor::Middle) };
            if bg {
                let hw = text_width(&text, size) / 2.0 + size * 0.2;
                let hh = size * 0.6;
                let corners = [p(-hw, -hh), p(hw, -hh), p(hw, hh), p(-hw, hh)].map(|q| centre + text::rotate(q, angle));
                d.poly(&corners, true, 0.0, Ink::Plate, true);
            }
            d.styled_text(centre, &text, &style, Ink::Text);
        }
    }
}

/// Draws framed legend plates (`device.legend`) below visible devices on a 3D model view,
/// matching the 2D mounting layout appearance.
#[allow(clippy::too_many_arguments)]
fn draw_model_legend_plates(d: &mut dyn Draw, prj: &Project, cached: &CachedView, v: &ViewPlace, part: R, origin: P, k: f32, size: f32) {
    let pitch = LEGEND_LINE * size / LEGEND_TEXT;
    for dev in visible_items_cached(prj, cached, v, part, false) {
        let Some(lines) = legend_lines(prj, dev.item) else {
            continue;
        };
        let widest = lines.iter().map(|l| crate::text::drawn_width(l, size, false)).fold(0.0, f32::max) + 2.0;
        let (w, h) = ((LEGEND_PLATE.0 * k).max(widest), (LEGEND_PLATE.1 * k).max(pitch * lines.len() as f32 + 0.6));
        let top = origin + p(dev.rect.center().x, dev.rect.max.y + LEGEND_GAP) * k;
        d.rect(top - p(w / 2.0, 0.0), top + p(w / 2.0, h), 0.0, Ink::Plate, true);
        d.rect(top - p(w / 2.0, 0.0), top + p(w / 2.0, h), 0.18, Ink::Frame, false);
        let first = top.y + (h - pitch * lines.len() as f32) / 2.0 + pitch / 2.0;
        for (n, l) in lines.iter().enumerate() {
            d.text(p(top.x, first + n as f32 * pitch), l, size, Anchor::Center, VAnchor::Middle, Ink::Text);
        }
    }
}

/// A legacy 3D hand dimension line standing off the measured points with extension lines and ticks.
fn draw_hand_dimension(d: &mut dyn Draw, a: P, b: P, len: f32) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l = dx.hypot(dy);
    let (nx, ny) = if l > 0.01 { (dy / l, -dx / l) } else { (0.0, -1.0) };
    let (a2, b2) = (p(a.x + nx * HAND_DIM_OFFSET, a.y + ny * HAND_DIM_OFFSET), p(b.x + nx * HAND_DIM_OFFSET, b.y + ny * HAND_DIM_OFFSET));
    for (from, to) in [(a, a2), (b, b2)] {
        d.line(from, p(to.x + nx * 1.5, to.y + ny * 1.5), 0.13, Ink::Frame, false);
        d.line(p(to.x - nx - ny, to.y - ny + nx), p(to.x + nx + ny, to.y + ny - nx), 0.25, Ink::Frame, false);
    }
    d.line(a2, b2, 0.18, Ink::Frame, false);
    let m = p((a2.x + b2.x) / 2.0, (a2.y + b2.y) / 2.0);
    let text = format!("{len:.0}");
    if nx.abs() > ny.abs() {
        let h = if nx > 0.0 { Anchor::Left } else { Anchor::Right };
        d.text(p(m.x + nx, m.y), &text, 2.5, h, VAnchor::Middle, Ink::Text);
    } else {
        d.text(p(m.x + nx, m.y + ny), &text, 2.5, Anchor::Center, if ny > 0.0 { VAnchor::Top } else { VAnchor::Bottom }, Ink::Text);
    }
}

#[cfg(test)]
mod tests;
