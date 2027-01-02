//! Where the user defined properties are used, for the list of definitions: the counts, the filter and the places of one
//! property. They are read from the whole project in the background, again after a change but at most every [`EVERY`]
//! seconds; the counts before stay until then.

use super::super::library_items_ui::EVERY;
use super::{Action, Out, PropertiesUi};
use crate::jobs::Job;
use crate::session::Session;
use openecraft_core::model::Project;
use openecraft_core::properties::{self, Object, PropDef};
use openecraft_core::unused_items::property_uses::{self, Use, User, Uses};
use openecraft_i18n::{lang, tr, tr_fmt, with_lang, Lang};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::ui_kit::{card, card_header_with, row_from_right};

/// Which user defined properties the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    Used,
    Unused,
    Deprecated,
}

impl Usage {
    pub const ALL: [Usage; 3] = [Usage::Used, Usage::Unused, Usage::Deprecated];

    pub fn title(self) -> &'static str {
        match self {
            Usage::Used => tr("Used"),
            Usage::Unused => tr("Unused"),
            Usage::Deprecated => tr("Deprecated"),
        }
    }
}

#[derive(Default)]
pub struct UsesUi {
    pub filter: Option<Usage>,
    /// The key of the property whose places are listed.
    pub shown: Option<String>,
    /// The places last found, or why they could not be.
    found: Option<Result<Uses, String>>,
    /// The project, its generation and the language `found`, or what the job finds, is made for.
    made: Option<(u32, u64, Lang)>,
    job: Option<Job<Result<Uses, String>>>,
    /// When the last job was started (the time of the window, seconds).
    begun: f64,
}

impl UsesUi {
    /// Takes what a job has found and starts the next one when the project changed since; `project` is the one shown
    /// and `now` the time of the window.
    pub fn update(&mut self, session: &Session, project: u32, ctx: &egui::Context, now: f64) {
        let state = (project, session.prj.generation(), lang());
        if self.made.is_some_and(|m| m.0 != project) {
            // Another project: not the places of the one before.
            *self = UsesUi { filter: self.filter, ..Default::default() };
        }
        if let Some(done) = self.job.as_ref().and_then(|job| job.take()) {
            self.job = None;
            self.found = Some(done.and_then(|found| found));
        }
        if self.job.is_some() || self.made == Some(state) {
            return;
        }
        let wait = self.begun + EVERY - now;
        if self.made.is_some() && wait > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return;
        }
        let (prj, lang) = (Project::clone(&session.prj), state.2);
        self.job = Some(Job::start(tr("Uses of the properties").to_string(), ctx, move || with_lang(lang, || property_uses::property_uses(&prj))));
        (self.made, self.begun) = (Some(state), now);
    }

    fn uses(&self) -> Option<&Uses> {
        self.found.as_ref()?.as_ref().ok()
    }

    /// In how many places the property is used; none while that is not known, and for a built-in one.
    pub fn count(&self, key: &str) -> Option<usize> {
        Some(self.uses()?.get(key)?.len())
    }

    /// Whether the filter lets `d` through.
    pub fn shows(&self, d: &PropDef) -> bool {
        match self.filter {
            None => true,
            Some(Usage::Deprecated) => d.deprecated,
            Some(Usage::Used) => self.count(&d.key).is_some_and(|n| n > 0),
            Some(Usage::Unused) => self.count(&d.key) == Some(0),
        }
    }

    /// The keys of the properties nothing uses.
    pub fn unused(&self) -> Vec<String> {
        self.uses().map(property_uses::unused).unwrap_or_default()
    }
}

/// The page and the item on it (0: the page alone) where `object` is shown.
pub fn place(prj: &Project, object: &Object) -> Option<(usize, u64)> {
    match object {
        Object::Page(id) => prj.pages.iter().position(|p| p.id == *id).map(|i| (i, 0)),
        Object::Function(id) => properties::find_symbol(prj, *id).map(|(page, s)| (page, s.id)),
        Object::Device(tag) => properties::device_place(prj, tag),
        Object::Cable(tag) => prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.cable_defs.iter().find(|c| c.cable == *tag)?.id))),
        _ => None,
    }
}

/// The object *Show* goes to; none for what has no place on a page.
fn shown_at(place: &Use) -> Option<&Object> {
    match &place.user {
        User::Object(o @ (Object::Page(_) | Object::Function(_) | Object::Device(_) | Object::Cable(_))) => Some(o),
        _ => None,
    }
}

/// The places of the property chosen by *Find where used*, with a jump to the objects.
pub fn places_card(ui: &mut egui::Ui, st: &mut PropertiesUi, out: &mut Out) {
    let Some(key) = st.uses.shown.clone() else { return };
    ui.add_space(4.0);
    let close = card(ui, |ui| {
        let close = card_header_with(ui, &tr_fmt!("Where {} is used", key), |ui| icons::button(ui, Icon::Close, tr("Close")).clicked());
        let places = match &st.uses.found {
            None => {
                ui.spinner();
                return close;
            }
            Some(Err(e)) => {
                ui.label(e);
                return close;
            }
            Some(Ok(uses)) => uses.get(&key).map(Vec::as_slice).unwrap_or_default(),
        };
        if places.is_empty() {
            ui.weak(tr("Nothing uses it"));
            return close;
        }
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::vertical().id_salt("pdb_places").max_height(180.0).auto_shrink([false, true]).show_rows(ui, height, places.len(), |ui, range| {
            for place in &places[range] {
                row_from_right(ui, |ui| {
                    if let Some(object) = shown_at(place) {
                        if ui.button(tr("Show")).clicked() {
                            out.action = Some(Action::Show(object.clone()));
                        }
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(place.title()).truncate()));
                });
            }
        });
        close
    });
    if close {
        st.uses.shown = None;
    }
}
