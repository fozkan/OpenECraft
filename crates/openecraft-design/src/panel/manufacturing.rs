//! Manufacturability of the panel layout: holes and cutouts too close to the sheet
//! edge or to each other, rails, ducts and busbars too short to cut or longer than
//! the stock, devices overhanging the end of their rail or rail devices without a
//! rail, and the load on the mounting plate and the door.

use crate::panel::EnclosureExt;
use super::checks::{item_name, CheckKind};
use super::{part_by_number, Enclosure, Face, ItemKind};
use crate::geom::R;
use crate::model::Project;
use crate::production::{all_openings, fixing_points, Hole, Opening, SheetExt};
use crate::issue::{Issue, Severity};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeSet;

/// Distance from a point to an opening's outline (negative inside).
fn opening_distance(o: &Opening, q: crate::geom::P) -> f32 {
    if o.round {
        return q.dist(o.center) - o.w / 2.0;
    }
    let l = o.local(q);
    if !o.is_rect() {
        // The nearest side; outside its corners the distance to the corner.
        let c: Vec<_> = o.corners().into_iter().map(|[x, y]| crate::geom::p(x as f32, -y as f32)).collect();
        let sides = || c.iter().enumerate().map(|(i, a)| (*a, c[(i + 1) % c.len()]));
        let off = sides().map(|(a, b)| crate::geom::dist_to_segment(l, a, b)).fold(f32::INFINITY, f32::min);
        let inside = crate::geom::inside_polygon(&c, l);
        return if inside { -off } else { off };
    }
    let dx = l.x.abs() - o.w / 2.0;
    let dy = l.y.abs() - o.h / 2.0;
    if dx > 0.0 && dy > 0.0 {
        (dx * dx + dy * dy).sqrt()
    } else {
        dx.max(dy)
    }
}

/// Free web between two openings (approximated by their bounding boxes for round
/// ones against rectangular ones, and for turned ones).
fn opening_gap(a: &Opening, b: &Opening) -> f32 {
    if a.round && b.round {
        return a.center.dist(b.center) - (a.w + b.w) / 2.0;
    }
    let (ra, rb) = (a.bounds(), b.bounds());
    let dx = (ra.center().x - rb.center().x).abs() - (ra.width() + rb.width()) / 2.0;
    let dy = (ra.center().y - rb.center().y).abs() - (ra.height() + rb.height()) / 2.0;
    if dx > 0.0 && dy > 0.0 {
        (dx * dx + dy * dy).sqrt()
    } else {
        dx.max(dy)
    }
}

/// Weight of the parts of a device, kg.
fn device_weight(prj: &Project, tag: &str) -> f32 {
    prj.devices
        .get(tag)
        .map(|d| d.parts.iter().filter_map(|r| part_by_number(prj, &r.number).map(|p| p.weight * r.quantity() as f32)).sum())
        .unwrap_or(0.0)
}

/// Cutouts and holes of a face in the restricted cut-out areas of the enclosure (its
/// maker's data); touching an area's edge is allowed.
fn restricted_cutouts(prj: &Project, e: &Enclosure, face: Face, opens: &[Opening], holes: &[Hole], push: &mut impl FnMut(CheckKind, Severity, Vec<u64>, String)) {
    let areas: Vec<R> = super::restricted_areas(prj, e, face, crate::parts::Restriction::Cutout).into_iter().map(|a| a.expand(-0.05)).collect();
    if areas.is_empty() {
        return;
    }
    let name = |id: u64| item_name(e, id);
    let mut reported = BTreeSet::new();
    for o in opens.iter().filter(|o| areas.iter().any(|a| a.overlaps(&o.bounds()))) {
        if reported.insert(o.item) {
            push(CheckKind::Manufacturing, Severity::Warning, vec![o.item], tr_fmt!("{}: cutout of {} on the {} lies in a restricted cut-out area", e.name, name(o.item), face.title()));
        }
    }
    for h in holes {
        let r = R::from_points(h.pos, h.pos).expand(h.diameter / 2.0);
        if areas.iter().any(|a| a.overlaps(&r)) && reported.insert(h.item) {
            push(CheckKind::Manufacturing, Severity::Warning, vec![h.item], tr_fmt!("{}: hole of {} on the {} lies in a restricted cut-out area", e.name, name(h.item), face.title()));
        }
    }
}

/// Items fitted with a drilling pattern their part does not have (anymore): they are
/// drilled with the part's own.
pub(super) fn missing_patterns(prj: &Project, e: &Enclosure, push: &mut impl FnMut(CheckKind, Severity, Vec<u64>, String)) {
    for it in e.items.iter().filter(|i| !i.pattern.is_empty()) {
        if part_by_number(prj, &it.part).is_none_or(|p| p.drilling_pattern(&it.pattern).is_none()) {
            push(
                CheckKind::Manufacturing,
                Severity::Warning,
                vec![it.id],
                tr_fmt!("{}: {} is fitted with drilling pattern {}, which its part {} does not have; it is drilled with the part's own", e.name, item_name(e, it.id), it.pattern, it.part),
            );
        }
    }
}

/// The check of the drilling data: the items of the cabinets whose holes or door cutouts are
/// assumed, one issue a sheet.
pub fn drilling_problems(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    for e in prj.layout.enclosures.iter().filter(|e| !e.is_room()) {
        for sheet in crate::production::sheets(e) {
            let ids = crate::production::unsure(e, prj, sheet).assumed;
            if ids.is_empty() {
                continue;
            }
            let names: Vec<String> = ids.iter().map(|id| item_name(e, *id)).collect();
            let issue = crate::issue!(Severity::Warning, None, "{}: no drilling data, holes or cutouts on the {} are assumed: {}", e.name, sheet.title(e), names.join(", "));
            v.push(issue.about(std::iter::once(e.id).chain(ids)).discriminated(sheet.key(e)));
        }
    }
    v
}

/// Of the sheets as they end up: also with the holes and cutouts of items that are not machined.
pub(super) fn check(prj: &Project, e: &Enclosure, push: &mut impl FnMut(CheckKind, Severity, Vec<u64>, String)) {
    let rules = &prj.layout.checks;
    let name = |id: u64| item_name(e, id);
    let mm = |v: f32| format!("{v:.1}");
    let m = CheckKind::Manufacturing;
    // Every sheet once: a mounting plane with what is on both of its sides.
    let mut faces: Vec<Face> = crate::production::sheets(e).into_iter().map(|s| s.face).collect();
    faces.dedup();
    for face in faces {
        // A door with nothing in it is still cut for the devices on the plate behind it.
        let opens = all_openings(e, &prj.parts, face);
        if opens.is_empty() && !e.items.iter().any(|i| i.face == face || matches!((i.face, face), (Face::Plane(a, _), Face::Plane(b, _)) if a == b)) {
            continue;
        }
        let title = super::plane_of(e, face).map_or_else(|| face.title().to_string(), |pl| pl.name.clone());
        let (fw, fh) = e.face_size(face);
        let holes = fixing_points(e, prj, face);
        let edge = |q: crate::geom::P| q.x.min(q.y).min(fw - q.x).min(fh - q.y);
        let mut reported = BTreeSet::new();
        for (i, h) in holes.iter().enumerate() {
            let d = edge(h.pos) - h.diameter / 2.0;
            if d < rules.hole_edge - 0.01 && reported.insert((h.item, h.item)) {
                push(
                    m,
                    Severity::Warning,
                    vec![h.item],
                    tr_fmt!("{}: hole Ø{} of {} on the {} is {} mm from the edge, at least {} mm required", e.name, mm(h.diameter), name(h.item), title, mm(d.max(0.0)), mm(rules.hole_edge)),
                );
            }
            for g in &holes[i + 1..] {
                if g.item == h.item {
                    continue;
                }
                let dist = g.pos.dist(h.pos);
                // Items fixed with the same screw share the hole.
                if dist < 0.5 && (g.diameter - h.diameter).abs() < 0.01 {
                    continue;
                }
                let web = dist - (g.diameter + h.diameter) / 2.0;
                let key = (h.item.min(g.item), h.item.max(g.item));
                if web < rules.hole_web - 0.01 && reported.insert(key) {
                    push(
                        m,
                        Severity::Warning,
                        vec![h.item, g.item],
                        tr_fmt!("{}: holes of {} and {} on the {} are too close ({} mm web, at least {} mm)", e.name, name(h.item), name(g.item), title, mm(web.max(0.0)), mm(rules.hole_web)),
                    );
                }
            }
            for o in opens.iter().filter(|o| o.item != h.item) {
                let web = opening_distance(o, h.pos) - h.diameter / 2.0;
                let key = (h.item.min(o.item), h.item.max(o.item));
                if web < rules.hole_web - 0.01 && reported.insert(key) {
                    push(
                        m,
                        Severity::Warning,
                        vec![h.item, o.item],
                        tr_fmt!("{}: hole of {} is too close to the cutout of {} on the {}", e.name, name(h.item), name(o.item), title),
                    );
                }
            }
        }
        restricted_cutouts(prj, e, face, &opens, &holes, push);
        // The free edge of the door and the walls (frame, reinforcement, hinges) takes no
        // cutout either.
        let edge_web = if matches!(face, Face::Plate | Face::Bottom | Face::Roof | Face::Plane(..)) { rules.cutout_web } else { rules.cutout_web.max(e.flange()) };
        for (i, o) in opens.iter().enumerate() {
            let d = if o.round {
                edge(o.center) - o.w / 2.0
            } else {
                let b = o.bounds();
                b.min.x.min(b.min.y).min(fw - b.max.x).min(fh - b.max.y)
            };
            if d < edge_web - 0.01 {
                push(
                    m,
                    Severity::Warning,
                    vec![o.item],
                    tr_fmt!("{}: cutout of {} on the {} is {} mm from the edge, at least {} mm required", e.name, name(o.item), title, mm(d.max(0.0)), mm(edge_web)),
                );
            }
            // The front of a device or accessory covers its cutout (seen in the door, one on the plate).
            if let Some(it) = e.item(o.item).filter(|it| matches!(it.kind, ItemKind::Device | ItemKind::Accessory)) {
                let b = o.bounds();
                let (x, y) = if face == Face::Door && it.face == Face::Plate { (it.x + e.face_offset(Face::Plate).x - e.face_offset(Face::Door).x, it.y + e.face_offset(Face::Plate).y - e.face_offset(Face::Door).y) } else { (it.x, it.y) };
                let beyond = (x - b.min.x).max(y - b.min.y).max(b.max.x - (x + it.w)).max(b.max.y - (y + it.h));
                if beyond > 0.05 {
                    push(
                        m,
                        Severity::Warning,
                        vec![o.item],
                        tr_fmt!("{}: cutout of {} on the {} reaches {} mm beyond its front", e.name, name(o.item), title, mm(beyond)),
                    );
                }
            }
            for q in opens[i + 1..].iter().filter(|q| q.item != o.item) {
                let web = opening_gap(o, q);
                if web < rules.cutout_web - 0.01 {
                    push(
                        m,
                        Severity::Warning,
                        vec![o.item, q.item],
                        tr_fmt!("{}: cutouts of {} and {} on the {} are too close ({} mm web, at least {} mm)", e.name, name(o.item), name(q.item), title, mm(web.max(0.0)), mm(rules.cutout_web)),
                    );
                }
            }
        }
    }
    for it in e.items.iter().filter(|i| i.kind.is_profile()) {
        let len = it.length();
        if rules.min_profile > 0.0 && len < rules.min_profile - 0.01 {
            push(m, Severity::Warning, vec![it.id], tr_fmt!("{}: {} of {} mm is shorter than {} mm and hard to cut", e.name, it.kind.title(), mm(len), mm(rules.min_profile)));
        }
        let stock = super::stock_length(prj, &it.part);
        if stock > 0.0 && len > stock + 0.01 {
            push(
                m,
                Severity::Info,
                vec![it.id],
                tr_fmt!("{}: {} of {} mm is longer than the stock length of {} mm and has to be joined", e.name, it.kind.title(), mm(len), mm(stock)),
            );
        }
    }
    // Devices on rails: within the rail; rail devices need one.
    for it in e.items.iter().filter(|i| i.kind == ItemKind::Device && i.face == Face::Plate) {
        let anchor = it.rail_anchor();
        // Older layouts can record only a raised device and an approximate rail profile.
        let rail = e.items.iter().find(|r| it.seated_on(r)).or_else(|| {
            e.items.iter().find(|r| {
                it.z > 0. && r.kind == ItemKind::Rail && r.face == it.face && r.horizontal()
                    && (r.x..=r.x + r.w).contains(&anchor.x) && (anchor.y - r.center().y).abs() <= it.h / 2.
            })
        });
        match rail {
            Some(r) if it.x < r.x - 0.01 || it.x + it.w > r.x + r.w + 0.01 => {
                push(m, Severity::Warning, vec![it.id, r.id], tr_fmt!("{}: {} overhangs the end of its mounting rail", e.name, name(it.id)));
            }
            Some(_) => {}
            None => {
                let on_rail = part_by_number(prj, &it.part).is_some_and(|p| p.mounting.to_lowercase().contains("rail"));
                if on_rail && it.z <= 0.01 {
                    push(m, Severity::Warning, vec![it.id], tr_fmt!("{}: {} is made for a mounting rail but sits directly on the plate", e.name, name(it.id)));
                }
            }
        }
    }
    check_loads(prj, e, push);
}

/// Load on the mounting plate and the door (enclosure part data `Plate load: 60 kg`).
fn check_loads(prj: &Project, e: &Enclosure, push: &mut impl FnMut(CheckKind, Severity, Vec<u64>, String)) {
    let m = CheckKind::Manufacturing;
    let mm = |v: f32| format!("{v:.1}");
    let enclosure = part_by_number(prj, &e.part);
    for (face, key) in [(Face::Plate, "Plate load"), (Face::Door, "Door load")] {
        let Some(text) = enclosure.as_deref().and_then(|p| p.data_value(key)) else { continue };
        let Some(limit) = crate::parts::kilograms(&text) else {
            if !text.contains(|c: char| c.is_ascii_digit()) {
                continue;
            }
            push(m, Severity::Warning, Vec::new(), tr_fmt!("{}: load not checked ({}): \"{}\" is not a load in kg, t, lb or N", e.name, face.title(), text));
            continue;
        };
        if limit <= 0.0 {
            continue;
        }
        let load: f32 = e
            .items
            .iter()
            .filter(|i| i.face == face)
            .map(|i| if i.kind == ItemKind::Device { device_weight(prj, &i.tag) } else { part_by_number(prj, &i.part).map(|p| p.weight).unwrap_or(0.0) })
            .sum();
        if load > limit + 0.001 {
            push(m, Severity::Warning, Vec::new(), tr_fmt!("{}: {} kg on the {} exceed its load of {} kg", e.name, mm(load), face.title(), mm(limit)));
        }
    }
}

#[cfg(test)]
mod tests;
