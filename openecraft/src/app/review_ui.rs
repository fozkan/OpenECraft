use super::{App, LeftTab};
use crate::editor::{ReviewInput, Tool};
use openecraft_core::geom::P;
use openecraft_core::review::{self, MarkupKind};
use openecraft_i18n::tr;
pub(crate) use openecraft_panes::app::review_ui::*;

impl App {
    /// Name for comments, markup, approvals, new revisions and the approval workflow (the
    /// name checked against the approvers), by `settings::signer`: a name the project server
    /// or the sign-in knows, else the override identity of Settings › General, else the
    /// account name of this computer, else the project's creator.
    pub(super) fn user_name(&self) -> String {
        let account = openecraft_core::settings::account_name();
        let fallback = if account.trim().is_empty() { self.session.prj.info.creator.clone() } else { account };
        openecraft_core::settings::signer(&self.remote.known_names(), &fallback)
    }

    pub(super) fn today(&self) -> String {
        openecraft_ui::io::today()
    }

    /// Adds what a review tool drew on the canvas, as one undo step.
    pub(super) fn review_input(&mut self, ctx: &egui::Context, input: ReviewInput) {
        let page = self.session.prj.pages[self.session.page].id;
        let (user, date) = (self.user_name(), self.today());
        let comment = matches!(input, ReviewInput::Comment(_));
        let step = match input {
            ReviewInput::Comment(at) => Step::AddComment { page, at, user, date },
            ReviewInput::Markup(kind, pen, a, b) => {
                let text = if kind == MarkupKind::Text && self.review_ui.markup_text.trim().is_empty() {
                    tr("Text").to_string()
                } else {
                    self.review_ui.markup_text.clone()
                };
                let text = if kind == MarkupKind::Text { text } else { String::new() };
                Step::AddMarkup(review::Markup { page, kind, pen, a, b, text, author: user, date, ..Default::default() })
            }
        };
        if self.review_edit(ctx, step) && comment {
            self.editor.set_tool(Tool::Select);
        }
    }

    fn review_edit(&mut self, ctx: &egui::Context, step: Step) -> bool {
        match review_edit(&mut self.session, &mut self.review_ui, step) {
            Ok(shown) => {
                if shown {
                    self.show_tab(LeftTab::Review);
                }
                true
            }
            Err(e) => {
                self.notify_error(ctx, e);
                false
            }
        }
    }

    /// Does what the Review pane asked.
    pub(super) fn review_asked(&mut self, ctx: &egui::Context, out: ReviewOut) {
        if out.import {
            self.io.open(ctx, crate::io::Purpose::PdfComments);
        }
        if let Some(page) = out.page {
            self.goto_page(page, 0);
        }
        for e in out.errors {
            self.notify_error(ctx, e);
        }
        if out.show {
            self.show_tab(LeftTab::Review);
        }
    }

    /// Selects the comment or markup at a click of the select tool.
    pub(super) fn review_pick(&mut self, at: P) {
        if !self.editor.review_layer {
            return;
        }
        let page = self.session.prj.pages[self.session.page].id;
        let tolerance = 6.0 / self.editor.zoom;
        self.review_ui.select(review::hit(&self.session.prj, page, at, tolerance));
        if self.review_ui.selected.is_some() {
            self.editor.selection.clear();
            self.show_tab(LeftTab::Review);
        }
    }

}

#[cfg(test)]
mod tests;
