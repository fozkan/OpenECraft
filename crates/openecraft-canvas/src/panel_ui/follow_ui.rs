//! The tool that lets routes follow others, click by click: the first one selects the route they
//! follow, the next one on it is where they go over to it, a third where they leave it; then on
//! along the next one. What is left open the automatic routing lays ([`manual::follow_along`]).

use super::scene3d::WayOf;
use super::{routing_ui, CopyOnWrite, PanelUi, Tool};
use egui::{Color32, Painter, Pos2, Shape, Stroke};
use openecraft_core::analysis::Analysis;
use openecraft_core::model::routing3d::{HandWay, RouteControl};
use openecraft_core::model::Project;
use openecraft_core::panel;
use openecraft_core::parts::vec3::V3;
use openecraft_core::routing3d::manual::{self, Along};
use openecraft_core::routing3d::RoutedItem;
use openecraft_i18n::{tr, tr_fmt};

/// What the tool has done since it was chosen.
#[derive(Clone, Debug, Default)]
pub(super) struct Following {
    /// The routes that follow, and how each was laid and ran before.
    routes: Vec<(String, Option<RouteControl>, Option<HandWay>)>,
    /// The stretches beside others clicked so far.
    along: Vec<Along>,
    /// The next one they are to follow, selected but without a start yet.
    picked: Option<String>,
    /// How the first of the routes was laid with which stretches clicked: undone and redone.
    laid: Vec<(Vec<Along>, Option<RouteControl>)>,
}

impl Following {
    pub(super) fn add(&mut self, prj: &Project, an: &Analysis, key: String) {
        let own = manual::control(&prj.layout, &key);
        let way = an.routing.hand_way(&key).cloned();
        self.routes.push((key, own, way));
    }

    /// Undo and redo take clicks back and bring them again; what else changed the routes begins anew.
    pub(super) fn as_laid(&mut self, prj: &Project) {
        let Some((key, own, _)) = self.routes.first() else { return };
        let now = manual::control(&prj.layout, key);
        if self.laid.is_empty() {
            self.laid.push((Vec::new(), own.clone()));
        }
        if self.laid.iter().any(|l| l.0 == self.along && l.1 == now) {
            return;
        }
        match self.laid.iter().rev().find(|l| l.1 == now) {
            Some(l) => (self.along, self.picked) = (l.0.clone(), None),
            None => {
                self.picked = None;
                self.along.clear();
                self.laid.clear();
                for r in &mut self.routes {
                    r.1 = manual::control(&prj.layout, &r.0);
                    r.2 = prj.layout.laying_rule(&r.0).and_then(|l| l.way.clone());
                }
            }
        }
    }

    /// Takes the last click back; false where there is none.
    fn take_back(&mut self) -> bool {
        if self.picked.take().is_some() {
            return true;
        }
        match self.along.last_mut() {
            Some(a) if a.from.is_some() && a.to.is_some() => a.to = None,
            Some(_) => self.picked = self.along.pop().filter(|a| a.from.is_some()).map(|a| a.leader),
            None => return false,
        }
        true
    }
}

/// The colour of the route followed while a place on it is set: not that of those that follow.
pub(super) fn leader_color() -> Color32 {
    crate::env::selection(Color32::from_rgb(255, 150, 40))
}

impl PanelUi {
    /// The routes that are to follow: at first the one selected.
    pub(super) fn take_followers(&mut self, prj: &Project, an: &Analysis) {
        if let Some(key) = self.control_key(an).filter(|_| self.hand.following.routes.is_empty()) {
            self.hand.following.add(prj, an, key);
        }
    }

    pub(super) fn first_follower(&self) -> &str {
        self.hand.following.routes.first().map_or("", |r| r.0.as_str())
    }

    pub(super) fn follows_now(&self, key: &str) -> bool {
        self.hand.following.routes.iter().any(|r| r.0 == key)
    }

    /// The route the next click sets a place on: the one selected last, or the one they run beside at
    /// the end so far, not left yet.
    pub(super) fn open_leader(&self) -> Option<String> {
        let f = &self.hand.following;
        f.picked.clone().or_else(|| f.along.last().filter(|a| a.to.is_none()).map(|a| a.leader.clone()))
    }

    /// The name of the routes that follow.
    fn followers_name(&self, an: &Analysis) -> String {
        let label = an.routing.item(self.first_follower()).map(|i| i.label.clone()).unwrap_or_default();
        match self.hand.following.routes.len() {
            0 | 1 => label,
            n => tr_fmt!("{} and {} more", label, n - 1),
        }
    }

    /// What the next click does.
    pub(super) fn follow_help(&self) -> &'static str {
        let f = &self.hand.following;
        match f.along.last() {
            _ if f.routes.is_empty() && !self.route_selected() => tr("Click the one that is to follow"),
            _ if f.picked.is_some() => tr("Set the start point"),
            Some(Along { to: None, .. }) => tr("Set the end point"),
            Some(_) => tr("Select the next one to follow"),
            None => tr("Select the one to follow"),
        }
    }

    /// Which routes follow, and beside which one they run so far.
    pub(super) fn follow_title(&self, an: &Analysis) -> String {
        let name = match self.hand.following.routes.is_empty() {
            true => self.control_key(an).and_then(|k| an.routing.item(&k)).map(|i| i.label.clone()).unwrap_or_default(),
            false => self.followers_name(an),
        };
        match (name.is_empty(), self.open_leader().and_then(|k| an.routing.item(&k))) {
            (true, _) => tr("Follow a route").to_string(),
            (_, Some(leader)) => tr_fmt!("{} follows {}", name, leader.label),
            (_, None) => tr_fmt!("Follow a route: {}", name),
        }
    }

    /// A click of the tool: on the route `on` where it runs at the place given; `more`: that one
    /// follows too, or no longer.
    pub(super) fn follow_click(&mut self, prj: &mut CopyOnWrite<'_>, an: &Analysis, on: Option<(String, V3)>, more: bool) {
        let Some((key, at)) = on else {
            self.show_followers(an);
            return;
        };
        let f = &mut self.hand.following;
        f.as_laid(prj);
        if more || f.routes.is_empty() {
            match f.routes.iter().position(|r| r.0 == key) {
                Some(n) if f.routes.len() > 1 => {
                    let (key, own, way) = f.routes.remove(n);
                    let _ = manual::follow_along(prj.write(), &an.routing, &an.wiring, &key, own.as_ref(), &[]);
                    manual::lie_as(prj.write(), &key, way.as_ref());
                }
                Some(_) => {}
                None if f.picked.as_ref() == Some(&key) || f.along.iter().any(|a| a.leader == key) => self.status = tr("A route cannot follow itself").to_string(),
                None => {
                    let (own, way) = (manual::control(&prj.layout, &key), an.routing.hand_way(&key).cloned());
                    let laid = if f.along.is_empty() { Ok(()) } else { manual::follow_along(prj.write(), &an.routing, &an.wiring, &key, own.as_ref(), &f.along) };
                    // One that cannot follow is left out: the clicks of the others stay.
                    if let Err(e) = laid {
                        self.status = e;
                        self.show_followers(an);
                        return;
                    }
                    f.routes.push((key, own, way));
                }
            }
            if self.hand.following.along.is_empty() {
                self.show_followers(an);
                self.status = tr_fmt!("{} is to follow: click the wire, cable or tube it runs beside", self.followers_name(an));
                return;
            }
            self.follow_again(prj, an);
            return;
        }
        if self.follows_now(&key) {
            self.status = tr("A route cannot follow itself").to_string();
            self.show_followers(an);
            return;
        }
        let f = &mut self.hand.following;
        match (f.picked.take(), f.along.last_mut()) {
            (Some(leader), _) if leader == key => f.along.push(Along { leader, from: Some(at), to: None }),
            (None, Some(a)) if a.leader == key && a.to.is_none() => a.to = Some(at),
            _ => {
                f.picked = Some(key);
                self.show_followers(an);
                return;
            }
        }
        self.follow_again(prj, an);
    }

    /// Lays the routes that follow along all that was clicked; the last click is taken back where
    /// one of them cannot.
    fn follow_again(&mut self, prj: &mut CopyOnWrite<'_>, an: &Analysis) {
        let mut f = std::mem::take(&mut self.hand.following);
        let lay = |prj: &mut Project, f: &Following| {
            f.routes.iter().try_for_each(|(key, own, way)| {
                manual::follow_along(prj, &an.routing, &an.wiring, key, own.as_ref(), &f.along)?;
                // (All of its clicks taken back.)
                manual::lie_as(prj, key, way.as_ref().filter(|_| f.along.is_empty()));
                Ok(())
            })
        };
        let done = lay(prj.write(), &f);
        if done.is_err() {
            f.take_back();
            let _ = lay(prj.write(), &f);
        }
        if let Some((key, ..)) = f.routes.first() {
            f.laid.push((f.along.clone(), manual::control(&prj.layout, key)));
        }
        let leader = f.along.last().and_then(|a| an.routing.item(&a.leader)).map(|i| i.label.clone());
        self.hand.following = f;
        self.show_followers(an);
        match (done, leader) {
            (Err(e), _) => self.status = e,
            (_, Some(leader)) => {
                let key = self.first_follower().to_string();
                self.watch(an, &key);
                self.status = tr_fmt!("{} follows {}: routing again…", self.followers_name(an), leader);
            }
            _ => self.status = tr_fmt!("{} is to follow: click the wire, cable or tube it runs beside", self.followers_name(an)),
        }
    }

    /// Takes the last click back.
    pub(super) fn follow_back(&mut self, prj: &mut CopyOnWrite<'_>, an: &Analysis) -> bool {
        let f = &mut self.hand.following;
        f.as_laid(prj);
        let laid = f.picked.is_none();
        if !f.take_back() {
            return false;
        }
        if laid {
            self.follow_again(prj, an);
        }
        true
    }

    pub(super) fn show_followers(&mut self, an: &Analysis) {
        let key = self.first_follower().to_string();
        if !key.is_empty() {
            self.select_kept(an, &key);
            self.hand.marker = None;
        }
    }

    /// The routes that follow beside the one selected, highlighted in the 3D view as that is.
    pub(super) fn other_followers(&self, an: &Analysis) -> Vec<WayOf> {
        let of = |it: &RoutedItem| it.wire.map_or_else(|| WayOf::Route(it.key.clone()), WayOf::Wire);
        self.hand.following.routes.iter().skip(1).filter_map(|r| an.routing.item(&r.0)).map(of).collect()
    }

    /// Draws them and the one they follow in the front view.
    pub(super) fn draw_followers(&self, an: &Analysis, prj: &Project, painter: &Painter, screen: &dyn Fn(V3) -> Pos2) {
        let pos = panel::positions(&prj.layout);
        for way in self.open_leader().and_then(|k| an.routing.item(&k)).map(|it| it.ways(&prj.layout, &pos)).unwrap_or_default() {
            painter.add(Shape::line(way.points.iter().map(|q| screen(*q)).collect(), Stroke::new(3.0, leader_color())));
        }
        for it in self.hand.following.routes.iter().skip(1).filter_map(|r| an.routing.item(&r.0)) {
            for way in it.ways(&prj.layout, &pos) {
                painter.add(Shape::line(way.points.iter().map(|q| screen(*q)).collect(), Stroke::new(2.0, super::wire_highlight())));
            }
        }
    }

    /// The menu entries of the tool for the route right-clicked; true where it has some.
    pub(super) fn follow_mode_menu(&mut self, ui: &mut egui::Ui, prj: &mut CopyOnWrite<'_>, an: &Analysis, menu: &routing_ui::RouteMenu) -> bool {
        if self.tool != Tool::FollowRoute || self.hand.following.routes.is_empty() || self.follows_now(&menu.key) {
            return false;
        }
        let (name, leader) = (self.followers_name(an), an.routing.item(&menu.key).map(|i| i.label.clone()).unwrap_or_default());
        let from = ui.button(tr_fmt!("{} follows {} from here", name, leader)).on_hover_text(tr("It goes over to this route here")).clicked();
        let to = ui.button(tr_fmt!("{} follows {} up to here", name, leader)).on_hover_text(tr("It leaves this route here; the automatic routing lays the way on")).clicked();
        if from || to {
            self.hand.following.as_laid(prj);
            self.hand.following.picked = None;
            let along = &mut self.hand.following.along;
            match along.last_mut() {
                Some(a) if to && a.leader == menu.key && a.to.is_none() => a.to = Some(menu.at),
                _ if to => along.push(Along { leader: menu.key.clone(), from: None, to: Some(menu.at) }),
                _ => along.push(Along { leader: menu.key.clone(), from: Some(menu.at), to: None }),
            }
            self.follow_again(prj, an);
            ui.close();
        }
        true
    }
}
