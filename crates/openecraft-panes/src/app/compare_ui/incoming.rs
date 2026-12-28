//! The check of an incoming project in the Compare window (roadmap 2.25): the project of the file compared with is
//! verified with the open project as the reference (`openecraft_analysis::incoming`), beside the window and without
//! changing either. What changed is the comparison of the window itself, so the report has the rest.

use crate::app::projects_ui::severity_icon;
use openecraft_analysis::incoming::{share_ids, verify_incoming_by_steps};
use openecraft_core::issue::Severity;
use openecraft_core::model::Project;
use openecraft_core::rules::Level;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::{Ctx, Handle, Outcome, Runner};
use std::sync::Arc;

/// A finding as shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub severity: Severity,
    pub text: String,
}

/// What the check of an incoming project found.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// No error in any of the three lists.
    pub passed: bool,
    /// The findings of the checks were compared with those of the reference; not without a common id.
    pub compared: bool,
    /// The data check.
    pub data: Vec<Line>,
    /// The findings of the checks the reference does not have, or all when they were not `compared`.
    pub findings: Vec<Line>,
    /// The violated planning rules.
    pub rules: Vec<Line>,
}

/// Checks `incoming` with `reference` as the reference; none when `go_on` ended it.
pub fn check(incoming: &Project, reference: &Project, go_on: &dyn Fn() -> bool) -> Option<Report> {
    let compared = share_ids(incoming, reference);
    let found = verify_incoming_by_steps(incoming, compared.then_some(reference), Vec::new(), go_on)?;
    let line = |severity, target: Option<(usize, u64)>, message: String| {
        let page = target.and_then(|(page, _)| incoming.pages.get(page));
        Line { severity, text: page.map_or_else(|| message.clone(), |p| format!("{}: {message}", p.name)) }
    };
    let rule = |level| match level {
        Level::Error => Severity::Error,
        Level::Warning => Severity::Warning,
        Level::Info => Severity::Info,
    };
    let items = |failed: &[openecraft_core::rules::Item]| failed.iter().map(|i| i.label.as_str()).collect::<Vec<_>>().join(", ");
    Some(Report {
        passed: found.passed(),
        compared,
        data: found.data.findings.iter().map(|f| line(f.severity, f.target, f.message.clone())).collect(),
        findings: found.new_findings.iter().map(|i| line(i.severity, i.target, i.message())).collect(),
        rules: found.rules.iter().map(|r| Line { severity: rule(r.check.level), text: format!("{}: {} ({})", r.set, r.check.message, items(&r.failed)) }).collect(),
    })
}

/// The check of the project compared with.
#[derive(Default)]
pub struct Incoming {
    /// The check running and the revision of the open project it takes as the reference.
    job: Option<(u64, Handle<Option<Report>>)>,
    pub report: Option<(u64, Report)>,
    error: Option<String>,
}

impl Drop for Incoming {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Incoming {
    /// Starts the check with the project at the revision `rev` of its history as the reference.
    pub fn start(&mut self, incoming: &Arc<Project>, reference: &Project, rev: u64, runner: &Runner) {
        self.stop();
        (self.report, self.error) = (None, None);
        let (incoming, reference) = (incoming.clone(), reference.clone());
        self.job = Some((rev, runner.start(tr("Checking the project"), move |ctx: &Ctx<()>| check(&incoming, &reference, &|| ctx.check().is_ok()))));
        self.follow();
    }

    fn stop(&mut self) {
        if let Some((_, job)) = self.job.take() {
            job.cancel();
        }
    }

    /// Takes the report once the check is over.
    fn follow(&mut self) {
        let Some((rev, outcome)) = self.job.as_ref().and_then(|(rev, job)| Some((*rev, job.take()?))) else { return };
        self.job = None;
        match outcome {
            Outcome::Done(report) => self.report = report.map(|r| (rev, r)),
            Outcome::Failed(e) => self.error = Some(e),
            Outcome::Cancelled => {}
        }
    }

    /// The button that starts the check, and its report.
    pub fn show(&mut self, incoming: &Arc<Project>, reference: &Project, rev: u64, runner: Option<&Runner>, ui: &mut egui::Ui) {
        self.follow();
        ui.horizontal_wrapped(|ui| {
            if self.job.is_some() {
                ui.spinner();
                ui.label(tr("Checking the project"));
                if ui.button(tr("Cancel")).clicked() {
                    self.stop();
                }
                return;
            }
            let hint = tr("Checks the data of the project in the file and lists its check findings that this project does not have and the planning rules it violates. Neither project is changed.");
            if ui.button(tr("Check the project of the file")).on_hover_text(hint).clicked() {
                let inline = Runner::inline();
                self.start(incoming, reference, rev, runner.unwrap_or(&inline));
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(crate::style::error(), tr_fmt!("The check failed: {}", e));
        }
        let Some((of, report)) = &self.report else { return };
        openecraft_ui::ui_kit::card(ui, |ui| {
            if report.passed {
                // Errors both projects have are left out of a comparison.
                let text = if report.compared { tr("The check found no new errors in the project of the file") } else { tr("The check found no errors in the project of the file") };
                ui.colored_label(crate::style::ok(), text);
            } else {
                ui.colored_label(crate::style::error(), tr("The check found errors in the project of the file"));
            }
            if *of != rev {
                ui.weak(tr("This project has changed since the check"));
            }
            if !report.compared {
                ui.label(tr("The two projects have no IDs in common, so the check findings are not compared: all of the project of the file are listed"));
            }
            let findings = if report.compared { tr_fmt!("Check findings that this project does not have: {}", report.findings.len()) } else { tr_fmt!("Check findings: {}", report.findings.len()) };
            let lists = [
                ("data", tr_fmt!("Data of the project: {}", report.data.len()), &report.data),
                ("findings", findings, &report.findings),
                ("rules", tr_fmt!("Violated planning rules: {}", report.rules.len()), &report.rules),
            ];
            for (id, title, lines) in lists {
                if lines.is_empty() {
                    ui.weak(title);
                    continue;
                }
                egui::CollapsingHeader::new(title).id_salt(("incoming", id)).show(ui, |ui| {
                    let height = ui.spacing().interact_size.y;
                    egui::ScrollArea::both().id_salt(("incoming_scroll", id)).max_height(180.0).show_rows(ui, height, lines.len(), |ui, rows| {
                        for l in &lines[rows] {
                            ui.horizontal(|ui| {
                                ui.label(severity_icon(ui, l.severity));
                                ui.label(&l.text);
                            });
                        }
                    });
                });
            }
        });
    }
}
