//! The views of a mounting layout page as groups, one of each enclosure: their gaps, their scale and their titles.

use super::*;
use crate::model::{Gap, MountingDefaults};

/// What the views are grouped by along one axis: those lying over each other by more than half of the smaller one, from
/// the lowest coordinate on. `spans`: number, from, to.
fn clusters(mut spans: Vec<(usize, f32, f32)>) -> Vec<(Vec<usize>, f32, f32)> {
    spans.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut out: Vec<(Vec<usize>, f32, f32)> = Vec::new();
    for (n, from, to) in spans {
        match out.last_mut() {
            Some((of, a, b)) if b.min(to) - a.max(from) > 0.5 * (*b - *a).min(to - from) => {
                of.push(n);
                *b = b.max(to);
            }
            _ => out.push((vec![n], from, to)),
        }
    }
    out
}

/// Stands the group of view `i` with its gaps: its columns beside each other, the views of a column below each other.
/// View `keep` of it stays where it is.
pub fn arrange(prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [FaceView], i: usize, keep: usize) {
    let (group, gaps, stays) = (FaceView::group(views, i), page.applied(&views[i]).gaps, views[keep].at);
    let span = |views: &[FaceView], n: usize, axis: usize| {
        let half = view_extent(prj, kind, &views[n]) * 0.5;
        let (at, half) = (views[n].at[axis], if axis == 0 { half.x } else { half.y });
        (n, at - half, at + half)
    };
    let line_up = |views: &mut [FaceView], of: Vec<(Vec<usize>, f32, f32)>, axis: usize, gap: f32| {
        let mut end = None;
        for (moved, from, to) in of {
            let by = end.map_or(0.0, |end: f32| end + gap - from);
            moved.iter().for_each(|n| views[*n].at[axis] += by);
            end = Some(to + by);
        }
    };
    let columns = clusters(group.iter().map(|n| span(views, *n, 0)).collect());
    if let Some(Gap::Mm(gap)) = gaps[1] {
        for (column, ..) in &columns {
            let rows = clusters(column.iter().map(|n| span(views, *n, 1)).collect());
            line_up(views, rows, 1, gap);
        }
    }
    if let Some(Gap::Mm(gap)) = gaps[0] {
        line_up(views, columns, 0, gap);
    }
    let by = [stays[0] - views[keep].at[0], stays[1] - views[keep].at[1]];
    for n in group {
        views[n].at = [0, 1].map(|axis| ((views[n].at[axis] + by[axis]) * 100.0).round() / 100.0);
    }
}

/// Gives the group of view `i` its gaps; its first view stays.
pub fn set_gaps(prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [FaceView], i: usize, gaps: [Option<Gap>; 2]) {
    let group = FaceView::group(views, i);
    group.iter().for_each(|n| views[*n].gaps = gaps);
    arrange(prj, kind, page, views, i, group[0]);
}

/// Stands every group with the gaps it has from the page or itself; the first view of each stays.
pub fn arrange_all(prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [FaceView]) {
    for i in 0..views.len() {
        if FaceView::group(views, i)[0] == i {
            arrange(prj, kind, page, views, i, i);
        }
    }
}

/// What `format` makes of the title of view `i` of `page`.
pub fn title_example(prj: &Project, page: &Page, views: &[FaceView], i: usize, format: &str) -> String {
    let filled = |e| Titles::of_page(prj, page, views).fill(format, e, &views[i]);
    view_enclosure(prj, page.kind, &views[i]).map(filled).unwrap_or_default()
}

/// Gives the group of view `i` the scale `scale`, around view `i`; the gaps stay the same on the page.
pub fn scale_to(prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [FaceView], i: usize, scale: f32) {
    FaceView::scale_to(views, i, scale);
    arrange(prj, kind, page, views, i, i);
}

/// Adds `view` to its group.
pub fn add(prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut Vec<FaceView>, view: FaceView) {
    views.push(view);
    let last = views.len() - 1;
    let first = FaceView::group(views, last)[0];
    arrange(prj, kind, page, views, last, first);
}

/// Takes view `i` out of its group, where it stands, or back into it, with the scale and the gaps of the group.
pub fn set_independent(prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [FaceView], i: usize, on: bool) {
    if views[i].independent == on {
        return;
    }
    (views[i].independent, views[i].gaps) = (on, [None; 2]);
    let other = FaceView::group(views, i).into_iter().find(|n| *n != i);
    if let Some(n) = other {
        (views[i].scale, views[i].gaps) = (views[n].scale, views[n].gaps);
        arrange(prj, kind, page, views, i, n);
    }
}

/// What the titles of the views of a page say by themselves.
#[derive(Clone, Copy)]
pub(super) struct Titles {
    /// The enclosure: the page shows several.
    pub enclosure: bool,
    /// The scale: the views differ in it, or no other place of the page states it.
    pub scale: bool,
    pub hide_scale: bool,
}

impl Titles {
    /// What the titles of `views` on `page` say by themselves.
    pub fn of_page(prj: &Project, page: &Page, views: &[FaceView]) -> Titles {
        let mut shown = views.iter().filter_map(|v| view_enclosure(prj, page.kind, v)).map(|e| e.id);
        let first = shown.next();
        let one_scale = views.iter().all(|v| v.scale == views[0].scale);
        Titles { enclosure: shown.any(|id| Some(id) != first), scale: !one_scale || page.hide_enclosure_info, hide_scale: page.hide_scale }
    }

    /// `format` with its fields filled in for view `v` of `e`.
    pub fn fill(&self, format: &str, e: &Enclosure, v: &FaceView) -> String {
        let face = face_heading(e, v.face, v.door_inside);
        let scale = if self.hide_scale { String::new() } else { tr_fmt!("Scale 1:{}", v.scale) };
        let mut default = if self.enclosure { format!("{}  -  {face}", e.name) } else { face.clone() };
        if self.scale && !scale.is_empty() {
            default = format!("{default}  -  {scale}");
        }
        let text = format.replace("{default}", &default).replace("{view}", &face).replace("{enclosure}", &e.name).replace("{scale}", &scale);
        if scale.is_empty() && format.contains("{scale}") {
            // The dash beside the scale left out goes with it.
            return text.trim().trim_end_matches([' ', '-']).trim_start_matches("- ").to_string();
        }
        text
    }

    /// The title above view `v`, the letter of a detail first.
    pub fn title(&self, e: &Enclosure, v: &FaceView) -> String {
        let title = self.fill(v.title.as_deref().unwrap_or("{default}"), e, v);
        match (v.detail.is_empty(), title.is_empty()) {
            (true, _) => title,
            (false, true) => v.detail.clone(),
            (false, false) => format!("{}  -  {title}", v.detail),
        }
    }
}

#[cfg(test)]
mod tests;
