//! Review: comments with status and replies, redline / greenline markup (the
//! "Review" tab of the navigator and the review tools of the toolbar). The list of comments comes
//! from the view chosen ([`PaneViews`], roadmap 2.41 PR 8, [`CommentsView`]).

use super::edit_copy;
use super::pane_views::{self, PaneViews};
use crate::editor::{Editor, Tool};
use crate::session::Session;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::geom::P;
use openecraft_core::review::{self, Hit, Markup, MarkupKind, Pen, Record, Reply, Review, Status};
use openecraft_api::Plugins;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_view::{CommentRow, ViewParams};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use egui::{Color32, RichText};

#[derive(Default)]
pub struct ReviewUi {
    pub selected: Option<Hit>,
    /// List the comments of all pages, not only of the current one.
    pub all_pages: bool,
    /// Also list resolved and rejected comments.
    pub show_done: bool,
    pub pen: Pen,
    /// The reply typed so far and the comment it is typed for: shown and sent only for that one.
    pub reply: String,
    pub reply_for: Option<Target>,
    /// The row of the selected comment as listed, with its id (old files may repeat an id).
    comment_row: Option<(u64, usize)>,
    /// Text of the next text markup.
    pub markup_text: String,
    pub comments: CommentsView,
}

/// The comments of the view chosen, made by the session once per change of the
/// project ([`Session::view`]); the switches of the pane are applied when it is drawn
/// ([`ReviewUi::shown_comments`]).
#[derive(Default)]
pub struct CommentsView {
    /// Drawn since the last [`ReviewUi::update`]: a hidden pane asks for nothing.
    shown: bool,
    /// The generation of the project and the language the comments were asked for in; none while hidden.
    asked: Option<(u64, openecraft_i18n::Lang)>,
    /// The view last asked for.
    def: ViewDef,
    /// The comments below the heading of their group.
    groups: Vec<(String, Vec<CommentRow>)>,
    pub error: Option<String>,
}

impl ReviewUi {
    /// Brings the comments up to date, if the pane was drawn since the last call; before the panes
    /// are drawn, while the index is in the session.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins, views: &PaneViews) {
        let v = &mut self.comments;
        if !std::mem::take(&mut v.shown) {
            v.asked = None;
            return;
        }
        let def = views.shown(plugins, &session.prj, ReportRoot::Comment);
        let asked = Some((session.prj.generation(), openecraft_i18n::lang()));
        if v.def == def && v.asked == asked {
            return;
        }
        v.def = def;
        v.asked = asked;
        match session.view(plugins, &v.def.name, &ViewParams::default()) {
            Ok((tree, rows)) => {
                let comments = |at: Vec<usize>| at.into_iter().filter_map(|i| rows.rows[i].comment().cloned()).collect();
                v.groups = pane_views::groups(&v.def, &tree, &[]).into_iter().map(|(heading, at)| (heading, comments(at))).collect();
                v.error = rows.error.clone();
            }
            Err(e) => {
                v.groups.clear();
                v.error = Some(e);
            }
        }
    }

    /// Whether the comments are those of the project of the moment: if not, the pane asks for
    /// another frame.
    pub fn is_current(&self, session: &Session) -> bool {
        self.comments.asked == Some((session.prj.generation(), openecraft_i18n::lang()))
    }

    /// The comments the switches keep: those of the page `page` unless all pages are listed, done
    /// ones only when asked for or selected (`selected`), each with the heading of its group. Marks
    /// the pane drawn.
    pub fn shown_comments(&mut self, page: usize, selected: Option<Target>) -> Vec<(&str, &CommentRow)> {
        self.comments.shown = true;
        let keep = |c: &&CommentRow| (self.all_pages || c.page == Some(page)) && (self.show_done || !c.status.is_done() || selected == Some(Target::Comment { id: c.id, row: c.row }));
        self.comments.groups.iter().flat_map(|(heading, rows)| rows.iter().filter(keep).map(|c| (heading.as_str(), c))).collect()
    }

    /// Selects what the canvas or the requests pane hit.
    pub fn select(&mut self, hit: Option<Hit>) {
        self.selected = hit;
        self.comment_row = None;
    }

    /// Forgets the selection and the typed reply: another project came into the window.
    pub fn forget_project(&mut self) {
        self.select(None);
        self.reply.clear();
        self.reply_for = None;
    }

    /// Selects the comment in the row `row` of the stored list.
    pub fn select_comment(&mut self, id: u64, row: usize) {
        self.selected = Some(Hit::Comment(id));
        self.comment_row = Some((id, row));
    }

    /// The selected comment: the row it was listed in when it still holds it, else the first live one of its id.
    pub fn selected_comment(&self, review: &Review) -> Option<Target> {
        let Some(Hit::Comment(id)) = self.selected else { return None };
        match self.comment_row.filter(|&(i, row)| i == id && review.comments.get(row).is_some_and(|c| c.id == id && !c.deleted)) {
            Some((_, row)) => Some(Target::Comment { id, row }),
            None => Target::comment(review, id),
        }
    }
}

pub fn status_color(s: Status) -> Color32 {
    match s {
        Status::Open => crate::style::lock(),
        Status::InProgress => crate::style::info(),
        Status::Resolved => crate::style::ok(),
        Status::Rejected => crate::style::neutral(),
    }
}

pub fn pen_color(pen: Pen) -> Color32 {
    match pen {
        Pen::Red => Color32::from_rgb(220, 40, 40),
        Pen::Green => Color32::from_rgb(30, 160, 70),
    }
}

/// A comment or a markup of the stored lists: the id and the row the pane read it from, so that an old file that
/// repeats an id is addressed exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Comment { id: u64, row: usize },
    Markup { id: u64, row: usize },
}

impl Target {
    /// The target of the comment `id` as the pane shows it: the first one that is not deleted.
    pub fn comment(review: &Review, id: u64) -> Option<Target> {
        review.comments.iter().position(|c| c.id == id && !c.deleted).map(|row| Target::Comment { id, row })
    }
}

/// A click in the Review pane or on the page with a review tool, one undo step ([`review_step`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// A new comment on the page at the position, by the user on the date.
    AddComment { page: u64, at: P, user: String, date: String },
    /// A new markup (its id comes with the step).
    AddMarkup(Markup),
    /// Marks the markup as taken into the drawing, or not.
    MarkupDone(Target, bool),
    DeleteMarkup(Target),
    Status(Target, Status),
    /// The change request of the comment (0: none).
    Request(Target, u64),
    /// A reply to the comment, by the user on the date.
    Reply { target: Target, user: String, date: String, text: String },
    DeleteComment(Target),
}

/// Why a step or an edit of a comment or markup that is no longer there is refused.
pub fn gone() -> String {
    tr("The comment or markup is no longer in the project").to_string()
}

/// Runs the click `step` as one undo step (an edit still open, a text typed, is committed first); gives the hit of what
/// it added. The comment or markup it changes is addressed by its id and row as stored; when it is gone nothing changes
/// and the error is given. No plugin command covers these: they are steps of the pane.
pub fn review_step(session: &mut Session, step: Step) -> Result<Option<Hit>, String> {
    let mut added = None;
    match step {
        Step::AddComment { page, at, user, date } => edit_copy(session, "add_comment", |prj| {
            added = Some(Hit::Comment(review::add_comment(prj, page, at, &user, &date, "")));
            Ok(())
        }),
        Step::AddMarkup(markup) => edit_copy(session, "add_markup", |prj| {
            added = Some(Hit::Markup(review::add_markup(prj, markup)));
            Ok(())
        }),
        Step::MarkupDone(target, done) => change_markup(session, target, "set_markup_done", |m| m.done = done),
        Step::DeleteMarkup(target) => change_markup(session, target, "delete_markup", |m| m.deleted = true),
        Step::Status(target, status) => change_comment(session, target, "set_comment_status", |c| c.status = status),
        Step::Request(target, request) => change_comment(session, target, "set_comment_request", |c| c.request = request),
        Step::Reply { target, user, date, text } => change_comment(session, target, "reply_to_comment", |c| c.replies.push(Reply { author: user, date, text: text.trim().to_string() })),
        Step::DeleteComment(target) => change_comment(session, target, "delete_comment", |c| c.deleted = true),
    }?;
    Ok(added)
}

fn change_comment(session: &mut Session, target: Target, command: &str, f: impl FnOnce(&mut review::Comment)) -> Result<(), String> {
    edit_copy(session, command, |prj| {
        let Target::Comment { id, row } = target else { return Err(gone()) };
        let c = prj.review.comments.get_mut(row).filter(|c| c.id == id && !c.deleted).ok_or_else(gone)?;
        f(c);
        c.bump();
        Ok(())
    })
}

fn change_markup(session: &mut Session, target: Target, command: &str, f: impl FnOnce(&mut Markup)) -> Result<(), String> {
    edit_copy(session, command, |prj| {
        let Target::Markup { id, row } = target else { return Err(gone()) };
        let m = prj.review.markups.get_mut(row).filter(|m| m.id == id && !m.deleted).ok_or_else(gone)?;
        f(m);
        m.bump();
        Ok(())
    })
}

/// The text of a comment or of a text markup as typed so far: an edit that stays open while the user types, one undo
/// step at the commit after the gesture. Does nothing when the text is the stored one.
pub fn open_text(session: &mut Session, target: Target, text: &str) -> Result<(), String> {
    let mut after = session.prj.review.clone();
    let stored = match target {
        Target::Comment { id, row } => after.comments.get_mut(row).filter(|c| c.id == id && !c.deleted).map(|c| {
            let same = c.text == text;
            c.text = text.to_string();
            if !same {
                c.bump();
            }
            same
        }),
        Target::Markup { id, row } => after.markups.get_mut(row).filter(|m| m.id == id && !m.deleted).map(|m| {
            let same = m.text == text;
            m.text = text.to_string();
            if !same {
                m.bump();
            }
            same
        }),
    };
    match stored {
        None => Err(gone()),
        Some(true) => Ok(()),
        Some(false) => {
            // Made from the project's own field: the op fits.
            let op = TypedOp::set_field(FieldValue::review(session.prj.review.clone()), FieldValue::review(after));
            session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
        }
    }
}

/// Runs the click as one undo step; what it added is selected (then true: the pane is to be seen), what it deleted or
/// sent leaves the pane. The state of the pane stays as it is when the step fails.
pub fn review_edit(session: &mut Session, st: &mut ReviewUi, step: Step) -> Result<bool, String> {
    let reply = matches!(step, Step::Reply { .. });
    let delete = matches!(step, Step::DeleteComment(_) | Step::DeleteMarkup(_));
    let hit = review_step(session, step)?;
    if reply {
        st.reply.clear();
    }
    if delete {
        st.select(None);
    }
    let shown = hit.is_some();
    if hit.is_some() {
        st.select(hit);
    }
    Ok(shown)
}

/// What the Review pane asks of the window.
#[derive(Default)]
pub struct ReviewOut {
    pub errors: Vec<String>,
    /// A PDF to read comments from.
    pub import: bool,
    /// The page of the comment chosen, another than the one shown.
    pub page: Option<usize>,
    /// Something was added: the pane is to be seen.
    pub show: bool,
}

impl ReviewOut {
    /// The steps of the clicks of a frame, one undo step each.
    fn run(&mut self, session: &mut Session, st: &mut ReviewUi, steps: Vec<Step>) {
        for step in steps {
            match review_edit(session, st, step) {
                Ok(shown) => self.show |= shown,
                Err(e) => self.errors.push(e),
            }
        }
    }
}

/// The Review pane, whose reply is by `user`.
pub fn review_pane(session: &mut Session, editor: &mut Editor, st: &mut ReviewUi, user: &str, ui: &mut egui::Ui) -> ReviewOut {
    let mut out = ReviewOut::default();
    egui::ScrollArea::vertical().id_salt("review_tab").auto_shrink([false, false]).show(ui, |ui| review_content(session, editor, st, user, ui, &mut out));
    out
}

fn review_content(session: &mut Session, editor: &mut Editor, st: &mut ReviewUi, user: &str, ui: &mut egui::Ui, out: &mut ReviewOut) {
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut editor.review_layer, tr("Show on the pages"));
            ui.checkbox(&mut st.all_pages, tr("All pages"));
            ui.checkbox(&mut st.show_done, tr("Done ones too"));
            if ui.button(tr("Import PDF comments…")).on_hover_text(tr("Comments a reviewer made in a PDF export of the project (Acrobat or another PDF viewer)")).clicked() {
                out.import = true;
            }
        });
    });
    if let Tool::Markup(MarkupKind::Text, _) = editor.tool {
        openecraft_ui::ui_kit::card(ui, |ui| {
            ui.add(egui::TextEdit::multiline(&mut st.markup_text).hint_text(tr("Markup text")).desired_rows(2).desired_width(f32::INFINITY));
        });
        ui.add_space(6.0);
    }
    let page_id = session.prj.pages[session.page].id;
    let open = session.prj.review.live_comments().filter(|c| !c.status.is_done()).count();
    let mut goto = None;
    let selected = st.selected_comment(&session.prj.review);
    if !st.is_current(session) {
        // The comments follow in the next frame (`ReviewUi::update`).
        ui.ctx().request_repaint();
    }
    if let Some(e) = &st.comments.error {
        ui.label(e.as_str());
    }
    let comments = st.shown_comments(session.page, selected);
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header(ui, &tr_fmt!("Comments ({} open)", open));
        let mut above = "";
        for (heading, c) in &comments {
            if *heading != above {
                ui.strong(*heading);
                above = heading;
            }
            let this = selected == Some(Target::Comment { id: c.id, row: c.row });
            let mut job = egui::text::LayoutJob::default();
            let normal = egui::TextFormat { color: ui.visuals().text_color(), ..Default::default() };
            job.append(&format!("#{} ", c.number), 0.0, normal.clone());
            job.append(&format!("• {} ", c.status.title()), 0.0, egui::TextFormat { color: status_color(c.status), ..normal.clone() });
            job.append(&format!("{} · {}: {}", c.page_name, c.author, c.first_line()), 0.0, normal);
            if ui.selectable_label(this, job).opens("review_comment", (c.id, c.row), this).clicked() {
                goto = Some((c.page, c.id, c.row));
            }
        }
        if comments.is_empty() {
            ui.weak(tr("(no entries)"));
        }
    });
    if let Some((page, id, row)) = goto {
        if let Some(pi) = page {
            if pi != session.page {
                out.page = Some(pi);
            }
        }
        st.select_comment(id, row);
    }
    match st.selected_comment(&session.prj.review) {
        Some(target) => {
            ui.add_space(6.0);
            let menu = row_menu::actions(ui, "review_comment");
            comment_details(session, st, user, ui, target, out);
            menu.end_actions(ui.ctx());
        }
        // The comment is gone (deleted by another user of a shared project).
        None if matches!(st.selected, Some(Hit::Comment(_))) => st.select(None),
        None => {}
    }

    ui.add_space(6.0);
    let mut steps = Vec::new();
    let mut typed = None;
    let markups: Vec<(usize, review::Markup)> = session.prj.review.markups.iter().enumerate().filter(|(_, m)| !m.deleted && m.page == page_id).map(|(row, m)| (row, m.clone())).collect();
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header(ui, tr("Markup on this page"));
        if markups.is_empty() {
            ui.weak(tr("None – draw it with the redline / greenline tools of the toolbar."));
        }
        for (row, m) in markups {
            let menu = row_menu::begin(ui, ("markup", m.id));
            let target = Target::Markup { id: m.id, row };
            ui.horizontal_wrapped(|ui| {
                let label = RichText::new(format!("{} {}", m.pen.title(), m.kind.title())).color(pen_color(m.pen));
                if ui.selectable_label(st.selected == Some(Hit::Markup(m.id)), label).on_hover_text(format!("{} {}", m.author, m.date)).clicked() {
                    st.select(Some(Hit::Markup(m.id)));
                }
                let mut done = m.done;
                if ui.checkbox(&mut done, tr("taken over")).on_hover_text(tr("Taken into the drawing: drawn faded")).changed() {
                    steps.push(Step::MarkupDone(target, done));
                }
                if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                    steps.push(Step::DeleteMarkup(target));
                }
            });
            if m.kind == MarkupKind::Text && st.selected == Some(Hit::Markup(m.id)) {
                let mut text = m.text.clone();
                ui.add(egui::TextEdit::multiline(&mut text).desired_rows(2).desired_width(f32::INFINITY));
                if text != m.text {
                    typed = Some((target, text));
                }
            }
            menu.end(ui);
        }
    });
    if let Some((target, text)) = typed {
        out.errors.extend(open_text(session, target, &text).err());
    }
    out.run(session, st, steps);
}

fn comment_details(session: &mut Session, st: &mut ReviewUi, user: &str, ui: &mut egui::Ui, target: Target, out: &mut ReviewOut) {
    let Target::Comment { id, row } = target else { return };
    let Some(c) = session.prj.review.comments.get(row).cloned() else { return };
    // A reply typed for another comment is not this one's.
    if st.reply_for != Some(target) {
        st.reply.clear();
        st.reply_for = Some(target);
    }
    let mut steps = Vec::new();
    let mut text = c.text.clone();
    let (mut status, mut request) = (c.status, c.request);
    let comment_num = session.prj.review.comments[..=row].iter().filter(|c| !c.deleted).count();
    let req_shown = session.prj.review.request(request).map(|r| format!("{} {}", r.number, r.title)).unwrap_or_else(|| tr("(none)").to_string());
    let requests = review::sorted_requests(&session.prj);
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header(ui, &tr_fmt!("Comment #{} – {} {}", comment_num, c.author, c.date));
        ui.add(egui::TextEdit::multiline(&mut text).hint_text(tr("What should be checked or changed?")).desired_rows(3).desired_width(f32::INFINITY));
        egui::Grid::new(("comment_meta", id)).num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(tr("Status"));
            egui::ComboBox::from_id_salt(("comment_status", id)).selected_text(RichText::new(status.title()).color(status_color(status))).show_ui(ui, |ui| {
                for s in Status::ALL {
                    ui.selectable_value(&mut status, s, RichText::new(s.title()).color(status_color(s)));
                }
            });
            ui.end_row();
            ui.label(tr("Change request"));
            egui::ComboBox::from_id_salt(("comment_request", id)).selected_text(req_shown).width(160.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut request, 0, tr("(none)"));
                for r in &requests {
                    ui.selectable_value(&mut request, r.id, format!("{} {}", r.number, r.title));
                }
            });
            ui.end_row();
        });
        if !c.replies.is_empty() {
            openecraft_ui::ui_kit::hairline(ui);
            for r in &c.replies {
                ui.label(RichText::new(format!("{} {}", r.author, r.date)).small().weak());
                ui.label(&r.text);
            }
        }
        openecraft_ui::ui_kit::row_from_right(ui, |ui| {
            if ui.add_enabled(!st.reply.trim().is_empty(), egui::Button::new(tr("Reply"))).offered(tr("Reply")).clicked() {
                steps.push(Step::Reply { target, user: user.to_string(), date: openecraft_ui::io::today(), text: st.reply.clone() });
            }
            let w = ui.available_width().max(100.0);
            ui.add(egui::TextEdit::singleline(&mut st.reply).hint_text(tr("Reply…")).desired_width(w));
        });
        if icons::text_button(ui, Icon::Delete, tr("Delete comment")).clicked() {
            steps.push(Step::DeleteComment(target));
        }
    });
    if status != c.status {
        steps.push(Step::Status(target, status));
    }
    if request != c.request {
        steps.push(Step::Request(target, request));
    }
    if text != c.text {
        out.errors.extend(open_text(session, target, &text).err());
    }
    out.run(session, st, steps);
}

#[cfg(test)]
mod tests;
