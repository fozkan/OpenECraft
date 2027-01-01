//! Revisions window: revisions with their status, the release workflow (submit
//! for review, approve / reject, release) and the changes since the last released
//! revision.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use crate::session::Session;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::model::revision_style::MarkerLook;
use openecraft_core::model::checks::CheckScheme;
use openecraft_core::revision::{self, Status};
use openecraft_core::signoff::{self, Weak, SHOWN};
use openecraft_jobs::{Handle, Outcome, Runner};
use egui::{Color32, RichText};
use openecraft_i18n::{tr, tr_fmt};

#[derive(Default)]
pub struct RevisionsUi {
    pub name: String,
    pub date: String,
    pub author: String,
    pub description: String,
    /// Lock all pages when releasing.
    pub lock: bool,
    /// Note of an approval / rejection.
    pub note: String,
    /// Approvers as edited (comma separated).
    pub approvers: String,
    pub editing_approvers: bool,
    /// The typed index the user was warned about: it breaks the sequence of the numbering scheme
    /// (roadmap F19.4); creating it again takes it.
    pub warned: String,
    /// The revision (index) whose date, author and description are being corrected, as edited.
    pub editing: Option<RevisionEdit>,
    /// The safety checks off or lowered.
    pub weak: WeakChecks,
    pub outside: Outside,
    /// The revision (index) to delete once confirmed.
    pub deleting: Option<usize>,
}

/// The fields of a revision being corrected in the pane.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RevisionEdit {
    pub index: usize,
    pub date: String,
    pub author: String,
    pub description: String,
}

pub fn status_color(s: Status) -> Color32 {
    match s {
        Status::Draft => crate::style::neutral(),
        Status::InReview => crate::style::info(),
        Status::Approved => crate::style::ok(),
        Status::Rejected => crate::style::error(),
        Status::Released => crate::style::lock(),
        Status::Checkpoint => crate::style::neutral(),
    }
}

/// What a button of the open revision asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Submit,
    Withdraw,
    Discard,
    Decide(bool),
    Release,
}

/// What the user did in the pane, done after drawing as one undo step each.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Locks or unlocks the page (index).
    LockPage(usize, bool),
    /// Locks or unlocks all pages.
    LockAll(bool),
    /// Creates the revision of the form.
    Create,
    /// A button of the open revision (index).
    Revision(usize, Action),
    /// Marks the changes by the revision style of this name; empty: the built-in style.
    Style(String),
    /// Marks the changes since the revision of this name; empty: the last released one.
    Since(String),
    /// Numbers the revision index by the scheme of this name; empty: the built-in counting.
    IndexScheme(String),
    /// Corrects the date, author and description of a revision as edited.
    Edit(RevisionEdit),
    /// Deletes the revision (index), a released one too.
    Delete(usize),
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub struct RevisionsOut {
    /// Message of a revision step, or the reason it failed.
    pub notice: Option<Result<String, String>>,
    /// Select the page (index) and item.
    pub jump: Option<(usize, u64)>,
    /// Show the revision overview report.
    pub overview: bool,
}

/// Draws the pane; `user` signs a decision, `marks` is the editor's setting to mark changes.
#[allow(clippy::too_many_lines)]
pub fn revisions_pane(session: &mut Session, st: &mut RevisionsUi, user: &str, marks: &mut bool, ui: &mut egui::Ui) -> RevisionsOut {
    let mut out = RevisionsOut::default();
    {
        let mut create = false;
        let mut lock = None;
        let mut action = None;
        let r = &mut *st;
        if r.name.is_empty() {
            r.name = revision::next_name(&session.prj);
            r.date = session.prj.info.date.clone();
            r.author = match user.trim() {
                "" => openecraft_core::settings::signer(&[], &session.prj.info.creator),
                user => user.to_string(),
            };
        }
        let mut wf = session.prj.workflow.clone();
        let mut page_locked = session.prj.pages[session.page].locked;
        let locked = session.prj.pages.iter().filter(|p| p.locked).count();
        let open_rev = revision::open_revision(&session.prj);
        let mut marking = None;
        let mut edited = None;
        let mut look = None;
        ui.scope(|ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                openecraft_ui::ui_kit::card(ui, |ui| {
                    let rev_cols = [
                        Column::new("index", tr("Index")),
                        Column::new("status", tr("Status")),
                        Column::new("date", tr("Date")),
                        Column::new("author", tr("Author")),
                        Column::new("description", tr("Description")),
                        Column::new("actions", "").fixed(56.0),
                    ];
                    let mut rev_table = Table::new(ui, "revs", &rev_cols).max_height(240.0);
                    let rev_statuses: Vec<(Status, String)> = (0..session.prj.revisions.len())
                        .map(|i| (revision::status(&session.prj, i), revision::status_text(&session.prj, i)))
                        .collect();
                    if rev_table.fit_all_requested() {
                        rev_table.fit_all_content(ui, |col| -> Vec<&str> {
                            match col {
                                0 => session.prj.revisions.iter().take(500).map(|r| r.name.as_str()).collect(),
                                1 => rev_statuses.iter().take(500).map(|(_, s)| s.as_str()).collect(),
                                2 => session.prj.revisions.iter().take(500).map(|r| r.date.as_str()).collect(),
                                3 => session.prj.revisions.iter().take(500).map(|r| r.author.as_str()).collect(),
                                4 => session.prj.revisions.iter().take(500).map(|r| r.description.as_str()).collect(),
                                _ => Vec::new(),
                            }
                        });
                    } else if let Some(col) = rev_table.auto_size_column() {
                        match col {
                            0 => rev_table.fit_content(ui, col, session.prj.revisions.iter().map(|r| r.name.as_str())),
                            1 => rev_table.fit_content(ui, col, rev_statuses.iter().map(|(_, s)| s.as_str())),
                            2 => rev_table.fit_content(ui, col, session.prj.revisions.iter().map(|r| r.date.as_str())),
                            3 => rev_table.fit_content(ui, col, session.prj.revisions.iter().map(|r| r.author.as_str())),
                            4 => rev_table.fit_content(ui, col, session.prj.revisions.iter().map(|r| r.description.as_str())),
                            _ => {}
                        }
                    }
                    let mut rev_order: Vec<usize> = (0..session.prj.revisions.len()).collect();
                    if let Some(sort) = rev_table.sort() {
                        rev_order.sort_by(|&a, &b| {
                            let cell = |i: usize| match sort.column {
                                0 => session.prj.revisions[i].name.as_str(),
                                1 => rev_statuses[i].1.as_str(),
                                2 => session.prj.revisions[i].date.as_str(),
                                3 => session.prj.revisions[i].author.as_str(),
                                4 => session.prj.revisions[i].description.as_str(),
                                _ => "",
                            };
                            sort.compare(cell(a), cell(b))
                        });
                    }
                    let rev_wrap = rev_table.wrap();
                    rev_table.hold_order(ui, &mut rev_order);
                    rev_table.show_wrapped(ui, rev_order.len(), |ui, widths, base_height| {
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        rev_order.iter().map(|&i| {
                            let r = &session.prj.revisions[i];
                            [r.name.as_str(), rev_statuses[i].1.as_str(), r.date.as_str(), r.author.as_str(), r.description.as_str()]
                                .iter()
                                .enumerate()
                                .fold(base_height, |h, (c, txt)| {
                                    let Some(&w) = widths.get(c) else { return h };
                                    h.max(wrapped_cell_height(ui, txt, &font, w))
                                })
                        }).collect()
                    }, |_, _| {}, |row_ui, mut row| {
                        let i = rev_order[row.index()];
                        let r = &session.prj.revisions[i];
                        let (s, ref s_text) = rev_statuses[i];
                        let menu = row_menu::begin(row_ui, ("revision", &r.name, &r.date, &r.author, &r.description));
                        let cell_label = |ui: &mut egui::Ui, text: RichText, tip: &str| {
                            let label = if rev_wrap { egui::Label::new(text).wrap() } else { egui::Label::new(text).truncate() };
                            ui.add(label).on_hover_text(tip);
                        };
                        row.col(|ui| cell_label(ui, RichText::new(&r.name), &r.name));
                        row.col(|ui| cell_label(ui, RichText::new(s_text).color(status_color(s)), s_text));
                        row.col(|ui| cell_label(ui, RichText::new(&r.date), &r.date));
                        row.col(|ui| cell_label(ui, RichText::new(&r.author), &r.author));
                        row.col(|ui| cell_label(ui, RichText::new(&r.description), &r.description));
                        row.col(|ui| {
                            ui.horizontal(|ui| {
                                if icons::button(ui, Icon::PageProperties, tr("Edit date, author and description")).clicked() {
                                    st.editing = Some(RevisionEdit { index: i, date: r.date.clone(), author: r.author.clone(), description: r.description.clone() });
                                    st.deleting = None;
                                }
                                if icons::button(ui, Icon::Delete, tr("Delete revision")).clicked() {
                                    st.deleting = Some(i);
                                    st.editing = None;
                                }
                            });
                        });
                        menu.end_at(row_ui, &[row.response().rect]);
                    });
                    if session.prj.revisions.is_empty() {
                        ui.weak(tr("No revision yet. Changes are tracked from the first revision on."));
                    }
                    revision_edit_row(&session.prj, ui, &mut st.editing, &mut st.deleting, &mut edited);
                });

                ui.add_space(6.0);
                openecraft_ui::ui_kit::card(ui, |ui| {
                    egui::CollapsingHeader::new(RichText::new(tr("Approval workflow")).strong()).id_salt("workflow").default_open(wf.active()).show(ui, |ui| {
                        let rui = &mut *st;
                        if !rui.editing_approvers {
                            rui.approvers = wf.approvers.join(", ");
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.label(tr("Approvers"));
                            let resp = ui.add(egui::TextEdit::singleline(&mut rui.approvers).hint_text(tr("User names, separated by commas")).desired_width(260.0));
                            if resp.changed() {
                                wf.approvers = rui.approvers.split(',').map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
                            }
                            rui.editing_approvers = resp.has_focus();
                        });
                        if wf.active() {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(tr("Approvals needed"));
                                let n = wf.approvers.len();
                                ui.add(egui::DragValue::new(&mut wf.required).range(0..=n).clamp_existing_to_range(false));
                                ui.weak(if wf.required == 0 { tr("0 = all approvers") } else { "" });
                            });
                            ui.weak(tr("New revisions start as drafts, are submitted for review and can be released once approved."));
                        } else {
                            ui.weak(tr("Without approvers a new revision is released directly."));
                        }
                    });
                });

                agent_changes(session, &mut st.weak, &mut st.outside, ui);
                ui.add_space(6.0);
                if let Some(i) = open_rev {
                    openecraft_ui::ui_kit::card(ui, |ui| {
                        let rev = &session.prj.revisions[i];
                        let s = revision::status(&session.prj, i);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(tr_fmt!("Revision {}", rev.name)).strong());
                            ui.label(RichText::new(revision::status_text(&session.prj, i)).color(status_color(s)).strong());
                            if rev.round > 0 {
                                ui.weak(tr_fmt!("review round {}", rev.round));
                            }
                        });
                        let decisions = revision::decisions(&session.prj, i);
                        if s != Status::Draft {
                            let approved = decisions.iter().filter(|a| a.approved).count();
                            ui.label(tr_fmt!("{} of {} approvals", approved, wf.needed()));
                            for a in &decisions {
                                let (text, color) = if a.approved { (tr("approved"), crate::style::ok()) } else { (tr("rejected"), crate::style::error()) };
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(text).color(color));
                                    ui.label(format!("{} {}", a.user, a.date));
                                    if !a.note.is_empty() {
                                        ui.weak(&a.note);
                                    }
                                });
                            }
                        }
                        let is_approver = wf.is_approver(user);
                        let rui = &mut *st;
                        ui.horizontal_wrapped(|ui| match s {
                            Status::Draft => {
                                if wf.active() {
                                    if ui.button(tr("Submit for review")).clicked() {
                                        action = Some(Action::Submit);
                                    }
                                } else if ui.button(tr("Release")).clicked() {
                                    action = Some(Action::Release);
                                }
                                if ui.button(tr("Discard draft")).clicked() {
                                    action = Some(Action::Discard);
                                }
                            }
                            _ => {
                                if is_approver {
                                    ui.add(egui::TextEdit::singleline(&mut rui.note).hint_text(tr("Note")).desired_width(160.0));
                                    if icons::text_button(ui, Icon::Check, tr("Approve")).clicked() {
                                        action = Some(Action::Decide(true));
                                    }
                                    if icons::text_button(ui, Icon::Close, tr("Reject")).clicked() {
                                        action = Some(Action::Decide(false));
                                    }
                                } else {
                                    ui.weak(tr_fmt!("Approving needs an approver; you are \"{}\".", user));
                                }
                                if ui.button(tr("Submit again")).on_hover_text(tr("With the current pages; the approvals so far become void")).clicked() {
                                    action = Some(Action::Submit);
                                }
                                if ui.button(tr("Withdraw")).clicked() {
                                    action = Some(Action::Withdraw);
                                }
                                if s == Status::Approved {
                                    ui.checkbox(&mut rui.lock, tr("Lock all pages"));
                                    if ui.button(RichText::new(tr("Release")).strong()).clicked() {
                                        action = Some(Action::Release);
                                    }
                                }
                            }
                        });
                    });
                } else {
                    openecraft_ui::ui_kit::card(ui, |ui| {
                        let rui = &mut *st;
                        openecraft_ui::ui_kit::card_header(ui, tr("New revision"));
                        egui::Grid::new("newrev").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                            ui.label(tr("Index"));
                            ui.add(egui::TextEdit::singleline(&mut rui.name).desired_width(60.0));
                            ui.end_row();
                            if let Some(expected) = revision::breaks_sequence(&session.prj, &rui.name).filter(|_| rui.warned == rui.name.trim()) {
                                ui.label("");
                                ui.label(RichText::new(tr_fmt!("{} breaks the sequence of the numbering scheme, which continues with {}. Create it again to use it; the numbering continues from it.", rui.warned, expected)).color(crate::style::warning()));
                                ui.end_row();
                            }
                            ui.label(tr("Date"));
                            ui.add(egui::TextEdit::singleline(&mut rui.date).hint_text(tr("YYYY-MM-DD")).desired_width(100.0));
                            ui.end_row();
                            ui.label(tr("Author"));
                            ui.text_edit_singleline(&mut rui.author);
                            ui.end_row();
                            ui.label(tr("Description"));
                            ui.text_edit_multiline(&mut rui.description);
                            ui.end_row();
                        });
                        let label = if wf.active() {
                            tr("Create draft")
                        } else {
                            ui.checkbox(&mut rui.lock, tr("Release: lock all pages"));
                            tr("Create revision")
                        };
                        create = ui.add_enabled(!rui.name.trim().is_empty(), egui::Button::new(label)).clicked();
                    });
                }

                ui.add_space(6.0);
                openecraft_ui::ui_kit::card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr_fmt!("{} of {} pages locked", locked, session.prj.pages.len()));
                        if ui.button(tr("Lock all")).clicked() {
                            lock = Some(true);
                        }
                        if ui.button(tr("Unlock all")).clicked() {
                            lock = Some(false);
                        }
                        ui.checkbox(&mut page_locked, tr_fmt!("Page {} locked", session.prj.pages[session.page].name));
                    });
                });
                ui.add_space(6.0);
                openecraft_ui::ui_kit::card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let since = revision::marked_index(&session.prj).map(|i| session.prj.revisions[i].name.clone()).unwrap_or_default();
                        openecraft_ui::ui_kit::card_header(ui, &if since.is_empty() { tr("Changes").to_string() } else { tr_fmt!("Changes since revision {}", since) });
                        ui.checkbox(&mut *marks, tr("Revision marks"));
                        out.overview = icons::text_button(ui, Icon::Report, tr("Revision overview")).clicked();
                    });
                    marking = marking_choice(&session.prj, ui);
                    look = marker_look(&session.prj.revision_marking.marker, ui);
                    for pc in &session.analysis.changes {
                        let title = match pc.page {
                            Some(_) => tr_fmt!("Page {} ({})", pc.name, pc.changes.len()),
                            None => tr_fmt!("Page {} (deleted)", pc.name),
                        };
                        egui::CollapsingHeader::new(title).id_salt(("chg", pc.page_id)).show(ui, |ui| {
                            for c in &pc.changes {
                                let menu = row_menu::begin(ui, (pc.page_id, c.what, c.id, &c.label));
                                let text = if c.details.is_empty() { format!("{} {} {}", tr(c.what), c.kind.title(), c.label) } else { format!("{} {} {} ({})", tr(c.what), c.kind.title(), c.label, c.details_text()) };
                                match pc.page {
                                    Some(pi) if c.kind != revision::ChangeKind::Removed => {
                                        if ui.link(text.trim()).offered(tr("Show")).clicked() {
                                            out.jump = Some((pi, if c.what == "Page" { 0 } else { c.id }));
                                        }
                                    }
                                    _ => {
                                        ui.label(RichText::new(text.trim()).color(crate::style::error()));
                                    }
                                }
                                menu.end(ui);
                            }
                        });
                    }
                    if let Some(i) = revision::marked_index(&session.prj).filter(|_| session.analysis.changes.is_empty()) {
                        ui.weak(tr_fmt!("No changes since revision {}.", session.prj.revisions[i].name));
                    }
                });
            });
        });
        open_workflow(session, wf);
        if let Some(look) = look {
            open_marker_look(session, look);
        }
        let mut steps = Vec::new();
        steps.extend(edited);
        if page_locked != session.prj.pages[session.page].locked {
            steps.push(Step::LockPage(session.page, page_locked));
        }
        if create && confirm_index(&session.prj, st) {
            steps.push(Step::Create);
        }
        if let (Some(action), Some(i)) = (action, open_rev) {
            steps.push(Step::Revision(i, action));
        }
        if let Some(l) = lock {
            steps.push(Step::LockAll(l));
        }
        steps.extend(marking);
        for s in steps {
            if let Some(notice) = revisions_step(session, st, user, s) {
                out.notice = Some(notice);
            }
        }
    }
    out
}

/// What a person sees above the buttons that release: the setting for programs in force, the safety checks that are off or
/// lowered now, whoever did it and whenever, what programs changed since the last release and how many of their
/// suggestions wait.
fn agent_changes(session: &Session, weak: &mut WeakChecks, outside: &mut Outside, ui: &mut egui::Ui) {
    let prj = &session.prj;
    let changes = signoff::changes_since_release(prj);
    let waiting = prj.check_settings.suggestions.len();
    let weak = weak.of(session);
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.label(tr_fmt!("Programs and AI agents and the check settings: {}", super::check_ui::policy_title(prj.check_settings.agents))).on_hover_text(tr("An older version of OpenECraft that saved the project resets this to the default"));
        for w in weak {
            ui.label(RichText::new(w.text()).strong().color(crate::style::error()));
        }
        for name in outside.of(session) {
            ui.label(RichText::new(signoff::changed_outside(name)).color(crate::style::error()));
        }
        if !changes.is_empty() {
            ui.label(RichText::new(tr_fmt!("Check settings changed by programs and AI agents since the last release: {}", changes.len())).strong().color(crate::style::warning()));
            egui::ScrollArea::vertical().id_salt("agent_changes").max_height(160.0).show(ui, |ui| {
                for c in changes.iter().take(SHOWN) {
                    ui.horizontal_wrapped(|ui| {
                        if c.net.safety {
                            ui.label(RichText::new(tr("Safety check")).strong().color(crate::style::error()));
                        }
                        ui.label(signoff::change_text(&c.net));
                    });
                    if c.steps.len() > 1 {
                        egui::CollapsingHeader::new(tr_fmt!("{} changes", c.steps.len())).id_salt((&c.net.setting, &c.net.name)).show(ui, |ui| {
                            for step in c.steps.iter().take(SHOWN) {
                                ui.label(signoff::change_text(step));
                            }
                        });
                    }
                }
                if changes.len() > SHOWN {
                    ui.weak(tr_fmt!("{} more in the check settings", changes.len() - SHOWN));
                }
            });
        }
        if waiting > 0 {
            ui.weak(tr_fmt!("{} suggestions wait in the check settings", waiting));
        }
    });
}

/// The safety checks off or lowered, for the views before a release: which ones is known at once, their findings are counted
/// in a job, as that takes seconds on thousands of pages.
#[derive(Default)]
pub struct WeakChecks {
    /// Where they are counted (the editor gives the runner of its threads); none: here, at once.
    pub runner: Option<Runner>,
    /// What is shown, and the state of the project ([`crate::session::Prj::generation`]) and the language it is of.
    shown: Option<(State, Vec<Weak>)>,
    /// The count running, one at a time: the next starts when it is done.
    job: Option<(State, Handle<Vec<Weak>>)>,
    /// The state whose count failed: not started again by itself, the checks stay shown without a number.
    failed: Option<State>,
}

type State = (u64, openecraft_i18n::Lang);

impl WeakChecks {
    pub fn of(&mut self, session: &Session) -> &[Weak] {
        let now = (session.prj.generation(), openecraft_i18n::lang());
        if self.shown.as_ref().is_none_or(|(at, _)| *at != now) {
            let list = signoff::weakened_checks(&session.prj);
            self.shown = Some((now, list));
        }
        self.take(now);
        let open = self.shown.as_ref().is_some_and(|(_, list)| list.iter().any(|w| w.findings.is_none()));
        if open && self.job.is_none() && self.failed != Some(now) {
            let prj = openecraft_core::model::Project::clone(&session.prj);
            let runner = self.runner.clone().unwrap_or_else(Runner::inline);
            self.job = Some((now, runner.start(tr("Counting the findings of the safety checks"), move |_: &openecraft_jobs::Ctx| signoff::weak_checks(&prj))));
            // Where it ran at once.
            self.take(now);
        }
        self.shown.as_ref().map_or(&[], |(_, list)| list)
    }

    /// Takes the count that is done; one of an earlier state is dropped.
    fn take(&mut self, now: State) {
        let Some((of, outcome)) = self.job.as_ref().and_then(|(of, job)| Some((*of, job.take()?))) else { return };
        self.job = None;
        match outcome {
            Outcome::Done(list) if of == now => self.shown = Some((now, list)),
            Outcome::Done(_) => {}
            _ => {
                self.failed = Some(of);
                if let Some((_, list)) = self.shown.as_mut().filter(|(at, _)| *at == of) {
                    list.iter_mut().for_each(|w| w.uncounted = true);
                }
            }
        }
    }
}

/// The check schemes changed outside the program, asked of the history of the project folder when the schemes changed.
#[derive(Default)]
pub struct Outside {
    /// The folder and the schemes of General and of the other standards it is of.
    of: Option<(Option<String>, Vec<CheckScheme>)>,
    names: Vec<String>,
}

impl Outside {
    pub fn of(&mut self, session: &Session) -> &[String] {
        let prj = &session.prj;
        let schemes = || prj.check_settings.schemes.iter().chain(prj.standards.libraries.values().flat_map(|l| &l.check_scheme));
        if !self.of.as_ref().is_some_and(|(file, of)| *file == session.file_name && of.iter().eq(schemes())) {
            self.names = session.schemes_changed_outside();
            self.of = Some((session.file_name.clone(), schemes().cloned().collect()));
        }
        &self.names
    }
}

/// Does what the user asked for in the pane, as one undo step; gives the message of a revision step or the
/// reason a step failed (nothing changed then).
pub fn revisions_step(session: &mut Session, st: &mut RevisionsUi, user: &str, step: Step) -> Option<Result<String, String>> {
    match step {
        // By index: old files repeat page ids.
        Step::LockPage(page, locked) => super::edit_copy(session, "lock_page", |prj| {
            if let Some(pg) = prj.pages.get_mut(page) {
                pg.locked = locked;
            }
            Ok(())
        })
        .err()
        .map(Err),
        Step::LockAll(locked) => super::edit_copy(session, "lock_pages", |prj| {
            prj.pages.iter_mut().filter(|pg| pg.locked != locked).for_each(|pg| pg.locked = locked);
            Ok(())
        })
        .err()
        .map(Err),
        Step::Create => {
            let name = st.name.trim().to_string();
            let result = super::edit_copy(session, "create_revision", |prj| {
                revision::create(prj, &name, &st.date, &st.author, &st.description, st.lock);
                Ok(())
            });
            Some(result.map(|_| {
                st.name.clear();
                st.warned.clear();
                st.description.clear();
                if session.prj.workflow.active() { tr_fmt!("Draft of revision {} created", name) } else { tr_fmt!("Revision {} created", name) }
            }))
        }
        Step::Style(name) => super::edit_copy(session, "set_revision_marking", |prj| revision::set_marking(prj, Some(&name), None)).err().map(Err),
        Step::IndexScheme(name) => {
            let result = super::edit_copy(session, "revision_index", |prj| revision::set_index_scheme(prj, &name));
            // The form suggests the index of the scheme now.
            if result.is_ok() && revision::open_revision(&session.prj).is_none() {
                st.name.clear();
                st.warned.clear();
            }
            result.err().map(Err)
        }
        Step::Edit(e) => {
            let result = super::edit_copy(session, "edit_revision", |prj| revision::edit(prj, e.index, Some(&e.date), Some(&e.author), Some(&e.description)));
            Some(result.map(|_| {
                st.editing = None;
                tr_fmt!("Revision {} changed", session.prj.revisions.get(e.index).map_or("", |r| r.name.as_str()))
            }))
        }
        Step::Delete(i) => {
            let mut name = String::new();
            let result = super::edit_copy(session, "delete_revision", |prj| revision::delete(prj, i).map(|r| name = r.name));
            Some(result.map(|_| {
                st.deleting = None;
                // The form suggests the index after the revisions left.
                st.name.clear();
                st.warned.clear();
                tr_fmt!("Revision {} deleted", name)
            }))
        }
        Step::Since(name) => super::edit_copy(session, "set_revision_marking", |prj| {
            prj.revision_marking.since = name;
            Ok(())
        })
        .err()
        .map(Err),
        Step::Revision(i, action) => {
            let name = session.prj.revisions.get(i)?.name.clone();
            Some(match action {
                Action::Submit => super::edit_copy(session, "submit_revision", |prj| revision::submit(prj, i)).map(|_| tr_fmt!("Revision {} submitted for review", name)),
                Action::Withdraw => super::edit_copy(session, "withdraw_revision", |prj| {
                    revision::withdraw(prj, i);
                    Ok(())
                })
                .map(|_| tr_fmt!("Revision {} withdrawn", name)),
                Action::Discard => super::edit_copy(session, "discard_revision", |prj| {
                    revision::discard(prj, i);
                    Ok(())
                })
                .map(|_| {
                    st.name.clear();
                    tr_fmt!("Draft of revision {} discarded", name)
                }),
                Action::Decide(approved) => {
                    let date = openecraft_ui::io::today();
                    let result = super::edit_copy(session, "decide_revision", |prj| revision::decide(prj, i, user, &date, approved, st.note.trim()));
                    // The note is kept for another try when the decision was not recorded.
                    result.map(|_| {
                        st.note.clear();
                        if approved { tr_fmt!("Revision {} approved by {}", name, user) } else { tr_fmt!("Revision {} rejected by {}", name, user) }
                    })
                }
                Action::Release => super::edit_copy(session, "release_revision", |prj| revision::release(prj, i, st.lock)).map(|_| tr_fmt!("Revision {} released", name)),
            })
        }
    }
}

/// Whether the revision of the form is created: an index that breaks the sequence of the project's
/// numbering scheme of the revision index is not, the first time; the form warns about it then
/// (`warned`) and creates it when asked again.
pub fn confirm_index(prj: &openecraft_core::model::Project, st: &mut RevisionsUi) -> bool {
    let name = st.name.trim();
    if revision::breaks_sequence(prj, name).is_some() && st.warned != name {
        st.warned = name.to_string();
        return false;
    }
    true
}

/// The revision style the changes are marked by, the revision they are marked since and the
/// numbering scheme of the revision index with a preview, as the project has them; the step of a
/// new choice.
fn marking_choice(prj: &openecraft_core::model::Project, ui: &mut egui::Ui) -> Option<Step> {
    let mut step = None;
    ui.horizontal_wrapped(|ui| {
        let style = prj.revision_style().name.clone();
        ui.label(tr("Revision style"));
        let shown = if style.is_empty() { tr("Built-in style").to_string() } else { style.clone() };
        egui::ComboBox::from_id_salt("revision_style").selected_text(shown).show_ui(ui, |ui| {
            if ui.selectable_label(style.is_empty(), tr("Built-in style")).clicked() && !style.is_empty() {
                step = Some(Step::Style(String::new()));
            }
            for s in prj.resolved_items("revision_style", |s| s.revision_style.as_slice()).into_iter().filter(|s| !s.name.is_empty()) {
                if ui.selectable_label(s.name == style, &s.name).clicked() && s.name != style {
                    step = Some(Step::Style(s.name.clone()));
                }
            }
        });
        // Picked from the list of revisions, so that one that is no longer there shows as the default.
        let since = prj.revision_marking.since.trim();
        let since = if revision::by_name(prj, since).is_some() { since } else { "" };
        ui.label(tr("Marks since"));
        let shown = if since.is_empty() { tr("Last released revision").to_string() } else { since.to_string() };
        egui::ComboBox::from_id_salt("revision_since").selected_text(shown).show_ui(ui, |ui| {
            if ui.selectable_label(since.is_empty(), tr("Last released revision")).clicked() && !prj.revision_marking.since.is_empty() {
                step = Some(Step::Since(String::new()));
            }
            let mut names: Vec<&str> = Vec::new();
            for r in prj.revisions.iter().filter(|r| !r.name.is_empty()) {
                if !names.contains(&r.name.as_str()) {
                    names.push(&r.name);
                }
            }
            for name in names {
                if ui.selectable_label(name == since, name).clicked() && name != since {
                    step = Some(Step::Since(name.to_string()));
                }
            }
        });
    });
    ui.horizontal_wrapped(|ui| {
        let scheme = prj.revision_index_scheme();
        let chosen = scheme.map(|s| s.name.as_str()).unwrap_or_default();
        ui.label(tr("Index numbering"));
        let shown = if chosen.is_empty() { tr("Built-in counting").to_string() } else { chosen.to_string() };
        egui::ComboBox::from_id_salt("revision_index_scheme").selected_text(shown).show_ui(ui, |ui| {
            if ui.selectable_label(chosen.is_empty(), tr("Built-in counting")).on_hover_text(tr("A, B, ... Z, AA or 01, 02, ...")).clicked() && !chosen.is_empty() {
                step = Some(Step::IndexScheme(String::new()));
            }
            for s in prj.resolved_items("revision_index_scheme", |s| s.revision_index_scheme.as_slice()).into_iter().filter(|s| !s.name.is_empty() && s.check().is_ok()) {
                if ui.selectable_label(s.name == chosen, &s.name).clicked() && s.name != chosen {
                    step = Some(Step::IndexScheme(s.name.clone()));
                }
            }
        });
        if let Some(scheme) = scheme {
            ui.weak(tr_fmt!("Preview: {}", scheme.preview(5).join(", ")));
        }
    });
    step
}

/// The row below the revisions that corrects the revision being edited or asks before one is
/// deleted; `step` gets what was confirmed.
fn revision_edit_row(prj: &openecraft_core::model::Project, ui: &mut egui::Ui, editing: &mut Option<RevisionEdit>, deleting: &mut Option<usize>, step: &mut Option<Step>) {
    use openecraft_ui::ui_kit::text_field;
    if let Some(e) = editing.as_mut() {
        let Some(r) = prj.revisions.get(e.index) else {
            *editing = None;
            return;
        };
        ui.separator();
        ui.label(RichText::new(tr_fmt!("Revision {}", r.name)).strong());
        let mut close = false;
        egui::Grid::new("rev_edit").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label(tr("Date"));
            ui.add(text_field(ui, &mut e.date, 100.0).hint_text(tr("YYYY-MM-DD")));
            ui.end_row();
            ui.label(tr("Author"));
            ui.add(text_field(ui, &mut e.author, 160.0));
            ui.end_row();
            ui.label(tr("Description"));
            ui.add(text_field(ui, &mut e.description, 260.0));
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button(tr("Save")).clicked() {
                *step = Some(Step::Edit(e.clone()));
            }
            close = ui.button(tr("Cancel")).clicked();
        });
        if close {
            *editing = None;
        }
    } else if let Some(i) = *deleting {
        let Some(r) = prj.revisions.get(i) else {
            *deleting = None;
            return;
        };
        ui.separator();
        let released = r.state == revision::State::Released;
        ui.colored_label(
            if released { crate::style::error() } else { ui.visuals().text_color() },
            if released { tr_fmt!("Delete the released revision {}? The pages it kept are lost; the project goes back to the revision before.", r.name) } else { tr_fmt!("Delete revision {}?", r.name) },
        );
        ui.horizontal(|ui| {
            if ui.button(RichText::new(tr("Delete")).color(crate::style::error())).clicked() {
                *step = Some(Step::Delete(i));
            }
            if ui.button(tr("Cancel")).clicked() {
                *deleting = None;
            }
        });
    }
}

/// The look of the revision triangles: shown, own colour, size; the look as changed.
fn marker_look(look: &MarkerLook, ui: &mut egui::Ui) -> Option<MarkerLook> {
    let mut after = look.clone();
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Revision markers"));
        let mut shown = !after.hidden;
        ui.checkbox(&mut shown, tr("Show")).on_hover_text(tr("Off: no triangle with the revision index, also where the revision style puts one"));
        after.hidden = !shown;
        ui.add_enabled_ui(shown, |ui| {
            let mut own = after.color.is_some();
            ui.checkbox(&mut own, tr("Own colour")).on_hover_text(tr("Off: the colour of the revision style's mark, else the highlight colour"));
            match (own, after.color) {
                (true, None) => after.color = Some([220, 0, 0]),
                (false, Some(_)) => after.color = None,
                _ => {}
            }
            if let Some(c) = after.color.as_mut() {
                ui.color_edit_button_srgb(c);
            }
            ui.label(tr("Size"));
            let mut size = after.height();
            ui.add(egui::DragValue::new(&mut size).range(MarkerLook::SIZES).speed(0.1).suffix(" mm").clamp_existing_to_range(false))
                .on_hover_text(tr("Height of the triangle; 3.8 mm unless changed"));
            if (size - after.height()).abs() > f32::EPSILON {
                after.size = if (size - MarkerLook::SIZE).abs() < 0.01 { 0.0 } else { size };
            }
        });
    });
    (after != *look).then_some(after)
}

/// The project's revision marker look `after`, as an edit that stays open while the user drags:
/// one undo step at the commit after the gesture.
pub fn open_marker_look(session: &mut Session, after: MarkerLook) {
    let before = session.prj.revision_marking.clone();
    let mut changed = before.clone();
    changed.marker = after;
    if changed != before {
        // Made from the project's own field: the op fits.
        _ = session.apply_ops(vec![Op::Typed(TypedOp::set_field(FieldValue::revision_marking(before), FieldValue::revision_marking(changed)))]);
    }
}

/// The approval workflow `after` instead of the project's, as an edit that stays open while the user types or
/// drags: one undo step at the commit after the gesture.
pub fn open_workflow(session: &mut Session, after: revision::Workflow) {
    if after != session.prj.workflow {
        // Made from the project's own field: the op fits.
        _ = session.apply_ops(vec![Op::Typed(TypedOp::set_field(FieldValue::workflow(session.prj.workflow.clone()), FieldValue::workflow(after)))]);
    }
}

#[cfg(test)]
mod tests;
