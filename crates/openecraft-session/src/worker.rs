//! The jobs the worker of a web page runs (roadmap 1.6): a page has one thread, so the
//! checks of the project run in a Web Worker with a second instance of the module
//! (`worker.js` beside the page, `openecraft_ui::io::JobWorker`). A job is a kind of
//! [`KINDS`] with its input and output as text: [`check_input`] writes what the checks
//! need (the project, the language, the plugins switched off, those loaded from archives,
//! the checks the editor has and the 3D routing it searched), the worker runs [`check`] on it, and
//! [`read_issues`] reads the issues it found back, with their message templates, so that
//! codes and finding keys (accepted issues) stay what they are when the checks run here.
//! No platform code: the tests run the worker's side here.

use crate::session::analyse;
use openecraft_api::trust::Signature;
use openecraft_api::Plugins;
use openecraft_core::analysis::QueryDb;
use openecraft_core::document::{base64_decode, base64_encode};
use openecraft_core::issue::{Fix, Issue, IssueText, Severity};
use openecraft_core::model::Project;
use openecraft_jobs::remote::Kind;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

/// The kind of job that checks the project.
pub const CHECK: &str = "check";

/// The kinds of job the worker runs.
pub const KINDS: &[Kind] = &[Kind { name: CHECK, run: check }];

/// Runs the job of kind `kind` on `input` (in the worker).
pub fn run(kind: &str, input: &str) -> Result<String, String> {
    openecraft_jobs::remote::run(KINDS, kind, input)
}

/// The error of a [`CHECK`] job whose worker has other checks than the editor.
const OTHER_CHECKS: &str = "the checks of the worker are not those of the editor";

/// The start of the error of a [`CHECK`] job in a language whose texts the worker lacks.
pub(crate) const NO_TEXTS: &str = "the worker has no texts of the language ";

/// The start of the error of a [`CHECK`] job whose project the worker cannot read (JSON
/// has no number that is not finite: such a coordinate arrives as `null`).
const UNREADABLE: &str = "the worker cannot read the project: ";

/// An error of a job that says the worker cannot check for this editor (it lacks the kind
/// or has other checks): the editor checks the project itself from then on. Other errors
/// (a project it cannot read, a check that failed there) are of the one job.
pub fn refused(error: &str) -> bool {
    error.starts_with(openecraft_jobs::remote::UNKNOWN_KIND) || error == OTHER_CHECKS
}

/// The plugins of the editor before it loads plugin folders and switches plugins off: the
/// built-in ones, the tools of the AI assistant (`output::TOOLS`, `output::HOSTED`) keeping their names. The worker starts
/// from the same.
pub fn plugins(today: Option<fn() -> String>) -> Plugins {
    let output = openecraft_api::output::TOOLS.iter().map(|t| t.name);
    let mut plugins = Plugins::new(output.chain(openecraft_api::output::HOSTED.iter().map(|t| t.name)));
    plugins.today = today;
    plugins
}

/// The plugins loaded from archives and switched on, in their order: name and archive in Base64.
type Archives = Vec<(String, String)>;

fn archives(plugins: &Plugins) -> Archives {
    let on = plugins.list().iter().filter(|l| l.enabled);
    on.filter_map(|l| Some((l.info.id.clone(), base64_encode(&l.archive.as_ref()?.bytes)))).collect()
}

/// Runs `f` with the plugins of the editor. Those of the last job are kept as long as the archives stay the same: their
/// modules are compiled once, and a plugin remembers the requests that ended at a limit.
fn with_plugins<R>(archives: Archives, disabled: &[String], f: impl FnOnce(&Plugins) -> R) -> R {
    thread_local!(static KEPT: RefCell<Option<(Archives, Plugins)>> = const { RefCell::new(None) });
    let kept = KEPT.with(|k| k.borrow_mut().take()).filter(|(of, _)| *of == archives);
    let (archives, mut plugins) = kept.unwrap_or_else(|| {
        let mut plugins = plugins(None);
        for (name, archive) in &archives {
            // One that is refused here is missed by the job. The editor checked the signatures and shows them.
            let _ = base64_decode(archive).map(|bytes| plugins.load_archive(name, bytes, &|_| Ok(Signature::None)));
        }
        (archives, plugins)
    });
    let ids: Vec<String> = plugins.list().iter().map(|l| l.info.id.clone()).collect();
    for id in ids {
        plugins.set_enabled(&id, !disabled.contains(&id));
    }
    let result = f(&plugins);
    KEPT.with(|k| *k.borrow_mut() = Some((archives, plugins)));
    result
}

/// What the worker needs to check a project as the editor would.
#[derive(Serialize, Deserialize)]
struct CheckInput<'a> {
    /// Language code of the messages.
    lang: &'a str,
    /// Ids of the plugins switched off.
    disabled: Vec<String>,
    /// Names of the checks the editor runs: the worker refuses the job when it has others.
    checks: Vec<String>,
    archives: Archives,
    /// The 3D routing the editor searched ([`QueryDb::routing_searched`]), taken instead of a search.
    routing: Option<String>,
    #[serde(borrow)]
    project: &'a serde_json::value::RawValue,
}

/// The input of a [`CHECK`] job: the project with the plugins and the language of the
/// editor and the 3D routing of `queries`.
pub fn check_input(prj: &Project, plugins: &Plugins, queries: &QueryDb, lang: openecraft_i18n::Lang) -> Result<String, String> {
    let project = serde_json::value::to_raw_value(prj).map_err(|e| e.to_string())?;
    let input = CheckInput {
        lang: lang.code(),
        disabled: plugins.disabled(),
        checks: plugins.checks().map(|c| c.name.clone()).collect(),
        archives: archives(plugins),
        routing: queries.routing_searched(),
        project: &project,
    };
    serde_json::to_string(&input).map_err(|e| e.to_string())
}

/// The [`CHECK`] job: the issues the checks of the editor find in the project of
/// [`check_input`], as [`read_issues`] reads them.
pub fn check(input: &str) -> Result<String, String> {
    let input: CheckInput = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let lang = language(input.lang)?;
    let (archives, disabled) = (input.archives.clone(), input.disabled.clone());
    with_plugins(archives, &disabled, |plugins| check_with(&input, lang, plugins))
}

fn language(code: &str) -> Result<openecraft_i18n::Lang, String> {
    let lang = openecraft_i18n::Lang::from_code(code).ok_or_else(|| format!("unknown language: {code}"))?;
    // Without its texts (the fetch of the catalog failed) the messages would differ from the
    // editor's: the editor checks this state itself.
    if !openecraft_i18n::loaded(lang) {
        return Err(format!("{NO_TEXTS}{code}"));
    }
    Ok(lang)
}

fn check_with(input: &CheckInput, lang: openecraft_i18n::Lang, plugins: &Plugins) -> Result<String, String> {
    let names: Vec<String> = plugins.checks().map(|c| c.name.clone()).collect();
    if names != input.checks {
        return Err(OTHER_CHECKS.to_string());
    }
    let prj = Project::read_json(input.project.get()).map_err(|e| format!("{UNREADABLE}{e}"))?;
    let mut cache = QueryDb::default();
    if let Some(routing) = &input.routing {
        // One that cannot be read is searched.
        let _ = cache.adopt_routing(routing);
    }
    let an = openecraft_i18n::with_lang(lang, || analyse(&prj, &mut cache, None, plugins.reports_of(&prj), |p, a, q| plugins.check_in(q, p, a), &|_| {}));
    write_issues(&an.issues)
}

/// An issue as the worker sends it.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Sent {
    severity: String,
    /// The English template of the message, or none for a finished text.
    key: Option<String>,
    /// The arguments of the template, or the finished text as the only one.
    args: Vec<String>,
    target: Option<(usize, u64)>,
    check: String,
    accepted: bool,
    /// The objects of the finding besides its target's item and its discriminator: part of its key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    objects: Vec<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    parts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    discriminator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fix: Option<SentFix>,
}

/// The quick fix of an issue as the worker sends it: its text as [`Sent`] has it, the command and its arguments.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct SentFix {
    key: Option<String>,
    args: Vec<String>,
    command: String,
    command_args: serde_json::Value,
}

fn sent_text(text: &IssueText) -> (Option<String>, Vec<String>) {
    match text {
        IssueText::Template { key, args } => (Some(key.to_string()), args.clone()),
        IssueText::Plain(text) => (None, vec![text.clone()]),
    }
}

/// A template is taken from the catalog, where every template of a built-in check is; one that is not there
/// becomes its finished text.
fn read_text(key: Option<String>, args: Vec<String>) -> IssueText {
    match key {
        Some(key) => match openecraft_i18n::catalog_key(&key) {
            Some(key) => IssueText::Template { key, args },
            None => {
                let args: Vec<&dyn std::fmt::Display> = args.iter().map(|a| a as &dyn std::fmt::Display).collect();
                IssueText::Plain(openecraft_i18n::fill(&key, &args))
            }
        },
        None => IssueText::Plain(args.into_iter().next().unwrap_or_default()),
    }
}

/// The issues as text for [`read_issues`].
pub fn write_issues(issues: &[Issue]) -> Result<String, String> {
    let sent: Vec<Sent> = issues
        .iter()
        .map(|i| {
            let (key, args) = sent_text(&i.text);
            let fix = i.fix.as_ref().map(|f| {
                let (key, args) = sent_text(&f.text);
                SentFix { key, args, command: f.command.clone(), command_args: f.args.clone() }
            });
            Sent { severity: i.severity.key().to_string(), key, args, target: i.target, check: i.check.clone(), accepted: i.accepted, objects: i.objects.clone(), parts: i.parts.clone(), discriminator: i.discriminator.clone(), fix }
        })
        .collect();
    serde_json::to_string(&sent).map_err(|e| e.to_string())
}

/// The issues of [`write_issues`] ([`read_text`]).
pub fn read_issues(text: &str) -> Result<Vec<Issue>, String> {
    let sent: Vec<Sent> = serde_json::from_str(text).map_err(|e| e.to_string())?;
    sent.into_iter()
        .map(|s| {
            let severity = Severity::from_key(&s.severity).ok_or_else(|| format!("unknown severity: {}", s.severity))?;
            let fix = s.fix.map(|f| Box::new(Fix { text: read_text(f.key, f.args), command: f.command, args: f.command_args }));
            Ok(Issue { severity, text: read_text(s.key, s.args), target: s.target, check: s.check, accepted: s.accepted, objects: s.objects, parts: s.parts, discriminator: s.discriminator, fix })
        })
        .collect()
}

#[cfg(test)]
mod tests;
