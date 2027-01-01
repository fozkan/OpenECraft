//! Saved views of the 3D view (roadmap F16.6): the view shown as the arguments of the command that saves it, a saved
//! one shown again, and the view Home goes to.

use super::{nav3d, view3d::default_cam, PanelUi, View};
use crate::commands::{self, Cmd};
use openecraft_core::model::panel::LayoutView;
use openecraft_core::model::Project;
use openecraft_parts::vec3::Orbit;
use serde_json::{json, Value};

/// The view settings a saved view keeps, with their names.
fn settings() -> impl Iterator<Item = (&'static str, Cmd)> {
    LayoutView::SETTINGS.into_iter().filter_map(|key| Some((key, commands::by_id(key)?.cmd)))
}

/// The settings that change which enclosures are shown, so where the point looked at of a view is.
const FRAMES: [&str; 3] = ["layout_lineup", "layout_all_enclosures", "layout_building"];

impl PanelUi {
    /// The 3D view shown, as the arguments of `save_layout_view`; none while another view or the site plan is shown.
    pub fn layout_view_args(&self, prj: &Project, name: &str) -> Option<Value> {
        let e = prj.layout.enclosures.get(self.enclosure).filter(|_| self.view == View::ThreeD && !self.site)?;
        let cam = self.cam?;
        let shown: Vec<&str> = settings().filter(|(_, cmd)| self.view_setting(*cmd) == Some(true)).map(|(key, _)| key).collect();
        let mut args = json!({
            "view": name.trim(),
            "enclosure": e.name,
            "yaw": cam.yaw.to_degrees().rem_euclid(360.0),
            "pitch": cam.pitch.to_degrees(),
            "distance": cam.dist,
            "x": cam.target[0],
            "y": cam.target[1],
            "z": cam.target[2],
            "shown": shown,
        });
        if let Some(s) = self.section {
            (args["section_axis"], args["section_at"], args["section_flip"]) = (s.axis.key().into(), s.at.into(), s.flip.into());
        }
        Some(args)
    }

    /// Shows the saved view `id`: its enclosure in 3D, looked at as saved, with what it shows. False when there is no
    /// such view or its enclosure is gone.
    pub fn show_layout_view(&mut self, prj: &Project, id: u64) -> bool {
        let Some(v) = prj.layout.views.iter().find(|v| v.id == id) else { return false };
        let Some(ei) = prj.layout.enclosures.iter().position(|e| e.id == v.enclosure) else { return false };
        self.switch_enclosure(ei);
        self.site = false;
        self.in_room = prj.layout.enclosures[ei].is_room();
        self.view = View::ThreeD;
        for (key, cmd) in settings() {
            if self.view_setting(cmd) != Some(v.shown.iter().any(|k| k == key)) {
                self.toggle_view_setting(cmd);
            }
        }
        (self.section, self.section_at, self.section_of) = (v.section, None, None);
        let fitted = default_cam(prj, &self.shown_3d(prj, ei));
        self.cam = Some(orbit(v, fitted));
        self.cam_goal = None;
        true
    }

    /// The view Home of the view cube goes to for the enclosure `ei`, if one was chosen: as saved, or only from its
    /// direction while other enclosures are shown than it was saved with.
    pub(super) fn home_view(&self, prj: &Project, ei: usize, fitted: Orbit) -> Option<Orbit> {
        let e = prj.layout.enclosures.get(ei).filter(|_| !self.site)?;
        let v = prj.layout.views.iter().find(|v| v.home && v.enclosure == e.id)?;
        let same = settings().filter(|(key, _)| FRAMES.contains(key)).all(|(key, cmd)| self.view_setting(cmd) == Some(v.shown.iter().any(|k| k == key)));
        let seen = orbit(v, fitted);
        Some(if same { seen } else { Orbit { yaw: seen.yaw, pitch: seen.pitch, ..fitted } })
    }
}

/// The camera of a saved view; `fitted` shows everything.
fn orbit(v: &LayoutView, fitted: Orbit) -> Orbit {
    let (yaw, pitch) = (v.yaw.to_radians(), v.pitch.to_radians().clamp(-nav3d::MAX_PITCH, nav3d::MAX_PITCH));
    if v.distance > 0.0 { Orbit { yaw, pitch, dist: v.distance.clamp(1.0, nav3d::MAX_DIST), target: v.target } } else { Orbit { yaw, pitch, ..fitted } }
}

#[cfg(test)]
mod tests;
