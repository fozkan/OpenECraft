//! The Page preview pane (roadmap F02.1): small pictures of the pages marked in the Pages pane, side by side. They are
//! drawn as the page pictures of the exports, one after the other by a job beside the window and only for the tiles on
//! screen. A picture is kept until the page draws something else.

use super::navigator::{PageAction, PageMarks};
use crate::jobs::Job;
use crate::session::Session;
use egui::{pos2, vec2, Color32, ColorImage, Rect, Sense, StrokeKind, TextureHandle};
use openecraft_core::analysis::Analysis;
use openecraft_core::model::Project;
use openecraft_core::settings;
use openecraft_formats::page_image::{thumbnail, Thumbnail};
use openecraft_i18n::{lang, tr, with_lang, Lang};
use openecraft_ui::icons::{self, Icon};
use std::collections::HashMap;
use std::sync::Arc;

/// The room of a picture in points: the proportions of an A sheet on its side.
const PICTURE: egui::Vec2 = vec2(240.0, 170.0);
/// The name below it.
const NAME: f32 = 18.0;
/// The space around both.
const MARGIN: f32 = 6.0;
/// The pixels of the width of a picture, more than its points for screens with a scale.
const PIXELS: f32 = 360.0;
/// The pictures kept at most: about 70 MB.
const KEPT: usize = 200;
/// The seconds without a change after which the pictures are compared with their pages.
const PAUSE: f64 = 0.4;

/// What a picture was drawn of: the states of the project and the analysis, the language, the settings of this computer.
type Of = (u64, u64, Lang, u64);

/// What a job gives: none when the page still draws the same.
type Drawn = Result<Option<Thumbnail>, String>;

struct Picture {
    of: Of,
    /// The number of its drawing ([`Thumbnail::drawing`]).
    drawing: Option<u64>,
    image: Result<TextureHandle, String>,
}

/// The state the pictures are to show.
struct State {
    of: Of,
    /// The time of the window it came.
    since: f64,
    /// The project and its analysis then, for the jobs: taken for the first, dropped after the last.
    source: Option<Arc<(Project, Analysis)>>,
}

/// What the pane of a project window keeps between frames.
#[derive(Default)]
pub struct PagePreviewUi {
    /// The ids of the pages shown.
    pages: Vec<u64>,
    /// The marks as they were last: other ones bring other pages.
    marks: PageMarks,
    /// The page clicked last, where a Shift+click begins.
    clicked: Option<u64>,
    pictures: HashMap<u64, Picture>,
    state: Option<State>,
    job: Option<(u64, Of, Job<Drawn>)>,
}

impl PagePreviewUi {
    /// Shows the pages `pages`, by id, until others than `marks` are marked.
    pub fn show(&mut self, pages: Vec<u64>, marks: &PageMarks) {
        (self.pages, self.marks, self.clicked) = (pages, marks.clone(), None);
    }

    /// Shows the pages marked when the marks changed. Without any the pages stay: opening one forgets the marks.
    fn follow(&mut self, prj: &Project, marks: &PageMarks) {
        if self.marks == *marks {
            return;
        }
        let pages: Vec<u64> = marks.marked().filter_map(|i| prj.pages.get(i)).map(|p| p.id).collect();
        if pages.is_empty() {
            self.marks = marks.clone();
        } else {
            self.show(pages, marks);
        }
    }

    /// Takes the picture a job has drawn.
    fn take(&mut self, shown: &[u64], ctx: &egui::Context) {
        let Some(done) = self.job.as_ref().and_then(|(.., job)| job.take()) else { return };
        let Some((page, of, _)) = self.job.take() else { return };
        let (drawing, image) = match done.flatten() {
            Ok(None) => {
                if let Some(picture) = self.pictures.get_mut(&page) {
                    picture.of = of;
                }
                return;
            }
            Ok(Some(t)) => (Some(t.drawing), Ok(ctx.load_texture("page_preview", ColorImage::from_rgba_premultiplied(t.size, &t.rgba), egui::TextureOptions::LINEAR))),
            Err(e) => (None, Err(e)),
        };
        if self.pictures.len() >= KEPT {
            self.pictures.retain(|id, _| shown.contains(id));
        }
        self.pictures.insert(page, Picture { of, drawing, image });
    }

    /// Has the next picture of the pages `shown` on screen drawn: first those without one, then, after a pause, those
    /// drawn of an earlier state.
    fn draw(&mut self, session: &Session, shown: &[u64], ctx: &egui::Context) {
        self.take(shown, ctx);
        // The window repaints when the job ends, and when the analysis is there.
        if self.job.is_some() || session.has_open_ops() || !session.analysis_current() {
            return;
        }
        let (of, now) = ((session.prj.generation(), session.analysis.id, lang(), settings::stamp()), ctx.input(|i| i.time));
        if self.state.as_ref().is_none_or(|s| s.of != of) {
            self.state = Some(State { of, since: now, source: None });
        }
        let Some(state) = &mut self.state else { return };
        let new = shown.iter().find(|id| !self.pictures.contains_key(*id));
        let Some(&page) = new.or_else(|| shown.iter().find(|id| self.pictures.get(*id).is_some_and(|p| p.of != of))) else {
            state.source = None;
            return;
        };
        let wait = state.since + PAUSE - now;
        if new.is_none() && wait > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return;
        }
        let source = state.source.get_or_insert_with(|| Arc::new((session.prj.clone(), session.analysis.copy()))).clone();
        let known = self.pictures.get(&page).and_then(|p| p.drawing);
        let lang = lang();
        let work = move || with_lang(lang, || drawn(&source.0, &source.1, page, known));
        self.job = Some((page, of, Job::start(tr("Page preview").to_string(), ctx, work)));
    }

    /// A click on the tile of page `i`, one of `pages`: it is marked alone, with Ctrl or Shift together with others.
    fn click(&mut self, i: usize, pages: &[usize], session: &Session, marks: &mut PageMarks, stamp: u64, keys: egui::Modifiers) {
        let prj: &Project = &session.prj;
        if keys.shift || keys.command {
            let from = self.clicked.and_then(|id| pages.iter().copied().find(|&p| prj.pages[p].id == id)).unwrap_or(session.page);
            marks.click(i, from, stamp, pages, !keys.shift, keys.shift);
        } else {
            marks.mark_only(i, stamp);
        }
        if !keys.shift {
            self.clicked = Some(prj.pages[i].id);
        }
        // Marked here, the tiles stay.
        self.marks = marks.clone();
    }

    /// The tile of page `i`; the click on it.
    fn tile(&self, ui: &mut egui::Ui, prj: &Project, i: usize, marked: bool) -> egui::Response {
        let page = &prj.pages[i];
        let rect = ui.allocate_space(tile_size()).1;
        let r = ui.interact(rect, egui::Id::unique(("page_preview_tile", page.id)), Sense::click());
        let name = format!("{}   {}", prj.page_full_name(page), page.description);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, marked, &name));
        let (painter, visuals) = (ui.painter().clone(), ui.visuals());
        if marked {
            painter.rect_filled(rect, 4.0, visuals.selection.bg_fill);
        } else if r.hovered() || r.has_focus() {
            painter.rect_filled(rect, 4.0, visuals.widgets.hovered.weak_bg_fill);
        }
        let room = Rect::from_min_size(rect.min + vec2(MARGIN, MARGIN), PICTURE);
        let (border, color) = (visuals.widgets.noninteractive.bg_stroke, if marked { visuals.selection.stroke.color } else { visuals.text_color() });
        let mut error = None;
        match self.pictures.get(&page.id).map(|p| &p.image) {
            Some(Ok(texture)) => {
                let size = texture.resolution_vec2();
                let sheet = Rect::from_center_size(room.center(), size * (room.size() / size).min_elem());
                painter.image(texture.id(), sheet, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                painter.rect_stroke(sheet, 0.0, border, StrokeKind::Outside);
            }
            Some(Err(e)) => {
                icons::paint(&painter, Rect::from_center_size(room.center(), vec2(24.0, 24.0)), Icon::Warning, crate::style::error());
                painter.rect_stroke(room, 0.0, border, StrokeKind::Outside);
                error = Some(e);
            }
            None => _ = painter.rect_stroke(room, 0.0, border, StrokeKind::Outside),
        }
        let text = egui::WidgetText::from(name.as_str()).into_galley(ui, Some(egui::TextWrapMode::Truncate), PICTURE.x, egui::TextStyle::Body);
        painter.galley(pos2(room.left(), room.bottom() + 2.0), text, color);
        r.on_hover_text(match error {
            Some(e) => format!("{name}\n{e}"),
            None => name,
        })
    }
}

/// The size of a tile.
fn tile_size() -> egui::Vec2 {
    PICTURE + vec2(2.0 * MARGIN, 2.0 * MARGIN + NAME)
}

/// The picture of the page with the id `page`, none when it still draws `known`.
fn drawn(prj: &Project, an: &Analysis, page: u64, known: Option<u64>) -> Drawn {
    let Some(i) = prj.pages.iter().position(|p| p.id == page) else { return Ok(None) };
    // A sheet higher than the room is drawn as narrow as it is shown.
    let (w, h) = openecraft_core::frame::of_page(prj, i).size();
    let width = PIXELS * (PICTURE.y / PICTURE.x * w / h).min(1.0);
    thumbnail(prj, an, i, (width.round() as u32).max(1), known)
}

/// The Page preview pane: the tiles of the pages marked in `marks`, the page list in the state `stamp`. A click marks a
/// page, a double click opens it.
pub fn page_preview_pane(session: &Session, st: &mut PagePreviewUi, marks: &mut PageMarks, stamp: u64, ui: &mut egui::Ui) -> PageAction {
    marks.follow(stamp);
    let prj: &Project = &session.prj;
    st.follow(prj, marks);
    let at: HashMap<u64, usize> = prj.pages.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    let pages: Vec<usize> = st.pages.iter().filter_map(|id| at.get(id).copied()).collect();
    let mut action = PageAction::None;
    if pages.is_empty() {
        ui.weak(tr("Select pages in the Pages pane with Ctrl+click or Shift+click, or choose Preview these pages in the menu of a page or group"));
        return action;
    }
    let (mut shown, mut clicked) = (Vec::new(), None);
    let (tile, gap) = (tile_size(), ui.spacing().item_spacing.x);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let columns = (((ui.available_width() + gap) / (tile.x + gap)) as usize).max(1);
        for row in pages.chunks(columns) {
            let place = Rect::from_min_size(ui.next_widget_position(), vec2(ui.available_width(), tile.y));
            if !ui.is_rect_visible(place) {
                ui.allocate_space(place.size());
                continue;
            }
            ui.horizontal(|ui| {
                for &i in row {
                    let r = st.tile(ui, prj, i, marks.is_marked(i));
                    shown.push(prj.pages[i].id);
                    if r.double_clicked() {
                        action = PageAction::Goto(i);
                    } else if r.clicked() {
                        clicked = Some(i);
                    }
                    r.context_menu(|ui| {
                        if ui.button(tr("Open in a new page tab")).clicked() {
                            action = PageAction::Goto(i);
                            ui.close();
                        }
                        if ui.button(tr("Page properties…")).clicked() {
                            action = PageAction::Properties(i);
                            ui.close();
                        }
                    });
                }
            });
        }
    });
    if let Some(i) = clicked {
        st.click(i, &pages, session, marks, stamp, ui.input(|input| input.modifiers));
        ui.ctx().request_repaint();
    }
    st.draw(session, &shown, ui.ctx());
    action
}

#[cfg(test)]
mod tests;
