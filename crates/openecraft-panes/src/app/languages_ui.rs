//! Project languages window: source and target languages of the project texts, the
//! translation dictionary (edit, collect, CSV for translators) and the export of the
//! documentation per language.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table};
use openecraft_i18n::{tr, tr_fmt};
use super::edit_copy;
use crate::jobs::Job;
use crate::session::Session;
use openecraft_api::Translator;
use std::collections::{BTreeMap, BTreeSet};
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::translation::extent::{self, Choice};
use openecraft_core::translation::{self, language_name, normalize_code, run::Run};
use egui::RichText;
use serde_json::{Map, Value};

#[derive(Default)]
pub struct LanguagesUi {
    pub open: bool,
    pub new_lang: String,
    /// The text typed for the list of the texts that are not translated.
    pub new_keep: String,
    pub filter: String,
    /// Show only lines without a translation into this language.
    pub untranslated: Option<String>,
    /// The machine translation being worked out beside the window.
    pub machine: Option<Machine>,
    /// A machine translation the command `machine_translate` asked for (Plugin commands): the target language and the
    /// name of the translator (empty: the first one). The pane starts it when it is drawn next.
    pub asked: Option<(String, String)>,
    /// The pages a run and the missing-word list are limited to (names and ranges; empty: all).
    pub pages: String,
    /// The working section they are limited to (empty: none).
    pub section: String,
    /// The translation run being worked out or shown.
    pub run: Option<PreviewRun>,
    /// A run the command `run_translation` asked for with a translator (Plugin commands): its arguments.
    pub asked_run: Option<Map<String, Value>>,
}

impl LanguagesUi {
    /// Forgets what was typed, asked of a translator and shown: another project came into the window.
    pub fn forget_project(&mut self) {
        *self = LanguagesUi { open: self.open, ..Default::default() };
    }
}

/// The answers of a translator for each language, by text.
type Answers = Vec<(String, BTreeMap<String, String>)>;

/// A translation run that is shown before it is applied.
pub struct PreviewRun {
    pub plan: Run,
    /// The translator working on what the system dictionary lacks.
    pub job: Option<Job<Result<Answers, String>>>,
}

/// A translator working beside the window: the translations by line.
pub type MachineJob = Job<Result<BTreeMap<String, String>, String>>;

/// A machine translation being worked out beside the window.
pub struct Machine {
    /// The target language.
    pub lang: String,
    /// The source language the lines were sent in.
    pub source: String,
    pub job: MachineJob,
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct LanguagesOut {
    /// Message about a change of the dictionary.
    pub notice: Option<String>,
    /// The dictionary as CSV to save.
    pub csv: Option<String>,
    /// Ask for a CSV file to import.
    pub import_csv: bool,
    /// Export the missing words as this export of the registry, with its arguments.
    pub missing_words: Option<(&'static str, Map<String, Value>)>,
    /// Ask for a filled list of missing words to import.
    pub import_missing: bool,
    /// Export all pages as PDF in this language.
    pub pdf: Option<String>,
    /// Reasons a click could not be done.
    pub errors: Vec<String>,
}

/// A click of the pane: one undo step each.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// Adds the language (its normalised code) to the target languages.
    AddTarget(String),
    /// Removes the language from the target languages (its translations stay in the dictionary).
    RemoveTarget(String),
    /// Shows the pages in these languages, in this order.
    Display(Vec<String>),
    /// Removes the language with all its translations.
    DeleteLanguage(String),
    /// Puts a text on the list of the texts that are not translated.
    Keep(String),
    /// Takes a text off that list.
    Unkeep(String),
    /// Translates the texts of this kind or leaves them as they are.
    TextKind(String, bool),
    /// Translates the texts on the pages of this type or leaves them as they are.
    PageType(String, bool),
    /// Adds the lines of the project texts to the dictionary.
    Collect,
    /// Removes the entries of the dictionary the project no longer uses.
    RemoveUnused,
}

/// Draws the pane; `translators` are those of the plugins (the first one translates). The fields edit a copy of the languages that becomes an edit of the session that stays open while
/// the user types (shortcut: clones the dictionary every frame, upgrade when one is large); the clicks are steps run
/// after drawing.
pub fn languages_pane(session: &mut Session, st: &mut LanguagesUi, translators: &[Translator], ui: &mut egui::Ui) -> LanguagesOut {
    let (mut export_csv, mut import_csv, mut pdf, mut machine) = (false, false, None, None);
    // shortcut: the first translator only, offer a choice when plugins bring several.
    let translator = translators.first();
    let (mut steps, mut errors) = (Vec::new(), Vec::new());
    let mut clicked = ScopeClicks::default();
    let missing = translation::missing_counts(&session.prj);
    let mut langs = session.prj.languages.clone();
    ui.scope(|ui| {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.weak(tr("Project texts (function texts, page descriptions, free texts, descriptions) are written in the source language; the dictionary translates them line by line. Reports and title blocks follow the output language."));
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Source language"));
                // What is typed is kept while the field has the focus: one letter is no code yet.
                let src_id = egui::Id::unique("languages_source_edit");
                let mut src = ui.data(|d| d.get_temp::<String>(src_id)).unwrap_or_else(|| langs.source.clone());
                let resp = ui.add(egui::TextEdit::singleline(&mut src).id(src_id).desired_width(50.0));
                if resp.has_focus() {
                    ui.data_mut(|d| d.insert_temp(src_id, src.clone()));
                } else {
                    ui.data_mut(|d| d.remove_temp::<String>(src_id));
                }
                if resp.changed() {
                    if let Some(c) = normalize_code(&src) {
                        langs.source = c;
                        langs.retain_display();
                    }
                }
                ui.separator();
                ui.label(tr("Target languages"));
                for (l, n) in &missing {
                    let menu = row_menu::begin(ui, ("target", l)).named(&language_name(l));
                    let text = if *n > 0 { tr_fmt!("{} ({} open)", language_name(l), n) } else { language_name(l) };
                    let mut parts = row_menu::label(ui, RichText::new(text).strong());
                    if let Some(t) = translator {
                        if st.machine.as_ref().is_some_and(|m| m.lang == *l) {
                            ui.spinner();
                        } else {
                            let hint = tr_fmt!("Sends the {} lines without a translation to {}; what it answers is marked as machine-made", n, openecraft_api::params::text(&t.title));
                            let translate = ui.add_enabled(*n > 0 && st.machine.is_none(), egui::Button::new(tr("Machine translation"))).on_hover_text(hint).offered(tr("Machine translation"));
                            parts.push(translate.rect);
                            if translate.clicked() {
                                machine = Some(l.clone());
                            }
                        }
                    }
                    let remove = icons::button(ui, Icon::Close, tr("Remove the language (its translations stay in the dictionary)"));
                    if remove.clicked() {
                        steps.push(Step::RemoveTarget(l.clone()));
                    }
                    let delete = icons::button(ui, Icon::Delete, tr("Remove the language and all its translations"));
                    if delete.clicked() {
                        steps.push(Step::DeleteLanguage(l.clone()));
                    }
                    parts.extend([remove.rect, delete.rect]);
                    menu.end_at(ui, &parts);
                }
                ui.add(egui::TextEdit::singleline(&mut st.new_lang).hint_text(tr("e.g. de, fr, it")).desired_width(90.0));
                let code = normalize_code(&st.new_lang).filter(|c| *c != langs.source && !langs.targets.contains(c));
                if ui.add_enabled_ui(code.is_some(), |ui| icons::text_button(ui, Icon::Plus, tr("Add"))).inner.on_hover_text(tr("ISO 639-1 language code")).clicked() {
                    steps.extend(code.map(Step::AddTarget));
                }
            });
            ui.horizontal_wrapped(|ui| display_languages(ui, &mut langs, &mut steps));
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Collect texts from the project")).on_hover_text(tr("Adds all lines of the project texts to the dictionary")).clicked() {
                    steps.push(Step::Collect);
                }
                if ui.button(tr("Remove unused entries")).clicked() {
                    steps.push(Step::RemoveUnused);
                }
                export_csv = ui.button(tr("Export CSV…")).on_hover_text(tr("Dictionary for translators: one column per language")).clicked();
                import_csv = ui.button(tr("Import CSV…")).clicked();
                ui.separator();
                for l in langs.all() {
                    if ui.button(tr_fmt!("PDF {}", l)).on_hover_text(tr_fmt!("Export all pages as PDF in {}", language_name(&l))).clicked() {
                        pdf = Some(l);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Filter"));
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut st.filter, 200.0));
                let shown = st.untranslated.as_deref().map(language_name).unwrap_or_else(|| tr("all lines").to_string());
                egui::ComboBox::from_id_salt("untranslated").selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.untranslated, None, tr("all lines"));
                    for l in &langs.targets {
                        ui.selectable_value(&mut st.untranslated, Some(l.clone()), tr_fmt!("not translated into {}", language_name(l)));
                    }
                });
            });
        });
        if !langs.targets.is_empty() {
            clicked = scope_bar(session, st, ui);
            run_preview(ui, st, &mut clicked);
        }
        keep_list(ui, st, &langs, &mut steps);
        extent_choice(ui, session, &mut steps);
        if langs.targets.is_empty() {
            ui.weak(tr("Add a target language to translate the project texts."));
        } else if langs.dictionary.is_empty() {
            ui.weak(tr("The dictionary is empty: collect the texts from the project."));
        }
        errors = dictionary_grid(ui, st, &mut langs, &mut steps);
    });
    let mut out = LanguagesOut { import_csv, pdf, errors, ..Default::default() };
    if let Err(error) = open_languages(session, langs) {
        out.errors.push(error);
    }
    let mut start = machine.zip(translator);
    if let Some((lang, name)) = st.asked.take() {
        match asked_translator(session, st, translators, &lang, &name) {
            Ok(asked) => start = Some(asked),
            Err(error) => out.errors.push(error),
        }
    }
    if let Some((lang, t)) = start {
        st.machine = Some(start_machine(session, t, lang, ui.ctx()));
    }
    if let Some(done) = st.machine.as_ref().and_then(|m| m.job.take()) {
        let m = st.machine.take().expect("a job was running");
        match done.and_then(|made| made).and_then(|made| machine_fill(session, &m.lang, &m.source, &made)) {
            Ok(notice) => out.notice = Some(notice),
            Err(error) => out.errors.push(error),
        }
    }
    for step in steps {
        match languages_step(session, st, step) {
            Ok(notice) => out.notice = notice.or(out.notice),
            Err(error) => out.errors.push(error),
        }
    }
    scope_clicks(session, st, clicked, translator, translators, ui.ctx(), &mut out);
    if export_csv {
        out.csv = Some(translation::to_csv(&session.prj));
    }
    out
}

/// The display languages in the order of the pages, each with buttons that move it forward and take it off, a list to add
/// one, and whether they share a line.
fn display_languages(ui: &mut egui::Ui, langs: &mut translation::Languages, steps: &mut Vec<Step>) {
    ui.label(tr("Display languages")).on_hover_text(tr("The languages the pages show the project texts in, in this order; without any the source language alone"));
    for (i, l) in langs.display.iter().enumerate() {
        let menu = row_menu::begin(ui, ("display", l)).named(&language_name(l));
        let mut parts = row_menu::label(ui, RichText::new(language_name(l)).strong());
        if i > 0 {
            let up = icons::button(ui, Icon::Upload, tr("Move up"));
            parts.push(up.rect);
            if up.clicked() {
                let mut display = langs.display.clone();
                display.swap(i, i - 1);
                steps.push(Step::Display(display));
            }
        }
        let remove = icons::button(ui, Icon::Close, tr("Do not show this language on the pages"));
        if remove.clicked() {
            steps.push(Step::Display(langs.display.iter().filter(|d| *d != l).cloned().collect()));
        }
        parts.push(remove.rect);
        menu.end_at(ui, &parts);
    }
    let free: Vec<String> = langs.all().into_iter().filter(|l| !langs.display.contains(l)).collect();
    ui.add_enabled_ui(!free.is_empty(), |ui| {
        egui::ComboBox::from_id_salt("display_add").selected_text(tr("Add")).show_ui(ui, |ui| {
            for l in &free {
                if ui.selectable_label(false, language_name(l)).clicked() {
                    steps.push(Step::Display(langs.display.iter().chain([l]).cloned().collect()));
                }
            }
        });
    });
    if langs.display.len() > 1 {
        let mut one_line = !langs.separator.is_empty();
        if ui.checkbox(&mut one_line, tr("On one line, separated by")).on_hover_text(tr("Otherwise the languages are one below the other")).changed() {
            langs.separator = if one_line { " / ".into() } else { String::new() };
        }
        if one_line {
            // An emptied field is no separator yet: the last one stays until another is typed.
            let id = egui::Id::unique("languages_separator_edit");
            let mut typed = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| langs.separator.clone());
            let resp = ui.add(egui::TextEdit::singleline(&mut typed).id(id).desired_width(40.0));
            if resp.changed() && !typed.is_empty() {
                langs.separator = typed.clone();
            }
            if resp.has_focus() {
                ui.data_mut(|d| d.insert_temp(id, typed));
            } else {
                ui.data_mut(|d| d.remove_temp::<String>(id));
            }
        }
    }
}

/// The clicks of the row of the pages to translate and of the preview of a run.
#[derive(Default)]
struct ScopeClicks {
    preview: bool,
    export: Option<&'static str>,
    import: bool,
    apply: bool,
    discard: bool,
}

/// The pages or the working section to translate, the run on them and their missing-word list as a file.
fn scope_bar(session: &Session, st: &mut LanguagesUi, ui: &mut egui::Ui) -> ScopeClicks {
    let mut c = ScopeClicks::default();
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Pages"));
        ui.add(egui::TextEdit::singleline(&mut st.pages).hint_text(tr("all, or e.g. 1-3, 5")).desired_width(120.0));
        if let Some(page) = session.prj.pages.get(session.page) {
            if ui.button(tr("This page")).clicked() {
                st.pages = session.prj.page_full_name(page);
            }
        }
        ui.label(tr("Working section"));
        super::files::section_combo(ui, &session.prj, &mut st.section);
        ui.separator();
        let hint = tr("Looks up the open texts of these pages and of the devices and cables on them in the system dictionary, then asks the translator of a plugin for the rest; nothing changes before you apply it");
        c.preview = ui.add_enabled(st.run.as_ref().is_none_or(|r| r.job.is_none()), egui::Button::new(tr("Preview translation"))).on_hover_text(hint).clicked();
        ui.separator();
        ui.label(tr("Missing words"));
        let hint = tr("The open texts of these pages for a translator: where each is used and a column for every target language");
        if ui.button(tr("Export CSV…")).on_hover_text(hint).clicked() {
            c.export = Some("missing_words");
        }
        if ui.button(tr("Export Excel…")).on_hover_text(hint).clicked() {
            c.export = Some("missing_words_xlsx");
        }
        c.import = ui.button(tr("Import list…")).on_hover_text(tr("Reads the list filled in by a translator and shows what it would change")).clicked();
    });
    c
}

/// The translations of the run, to be applied or discarded.
fn run_preview(ui: &mut egui::Ui, st: &LanguagesUi, c: &mut ScopeClicks) {
    let Some(run) = &st.run else { return };
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr_fmt!("{} translations", run.plan.lines.len())).strong());
            if run.job.is_some() {
                ui.spinner();
            }
            c.apply = ui.add_enabled(run.job.is_none() && !run.plan.lines.is_empty(), egui::Button::new(tr("Apply"))).on_hover_text(tr("Takes the translations into the dictionary as one step that can be undone")).clicked();
            c.discard = ui.button(tr("Discard")).clicked();
        });
        let height = ui.text_style_height(&egui::TextStyle::Body);
        egui::ScrollArea::vertical().id_salt("translation_run").max_height(160.0).auto_shrink([false, true]).show_rows(ui, height, run.plan.lines.len(), |ui, rows| {
            for l in &run.plan.lines[rows] {
                ui.horizontal(|ui| {
                    ui.weak(&l.language);
                    let text = RichText::new(tr_fmt!("{} becomes {}", l.text, l.translation));
                    let label = ui.label(if l.machine { text.color(crate::style::warning()) } else { text });
                    if l.machine {
                        label.on_hover_text(tr("Machine translation: editing it marks it reviewed"));
                    }
                    if l.elsewhere > 0 {
                        ui.weak(tr_fmt!("also in {} places outside these pages", l.elsewhere));
                    }
                });
            }
        });
    });
}

/// Does what was clicked in [`scope_bar`] and [`run_preview`], starts a run asked for by a command and takes the answers
/// of a translator.
fn scope_clicks(session: &mut Session, st: &mut LanguagesUi, c: ScopeClicks, first: Option<&Translator>, translators: &[Translator], ctx: &egui::Context, out: &mut LanguagesOut) {
    let args = || -> Map<String, Value> { [("pages", &st.pages), ("working_section", &st.section)].into_iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| (k.to_string(), Value::String(v.trim().to_string()))).collect() };
    if let Some(name) = c.export {
        out.missing_words = Some((name, args()));
    }
    out.import_missing = c.import;
    let mut start = c.preview.then(|| Ok((args(), first)));
    if let Some(asked) = st.asked_run.take() {
        let name = asked.get("translator").and_then(Value::as_str).map(str::trim);
        start = Some(openecraft_api::builtin::languages::translator(translators, name).map(|t| (asked, Some(t))));
    }
    if let Some(run) = start.map(|s| s.and_then(|(args, t)| start_run(session, &args, t, ctx))) {
        match run {
            Ok(run) => st.run = Some(run),
            Err(error) => out.errors.push(error),
        }
    }
    if let Some(run) = &mut st.run {
        if let Some(done) = run.job.as_ref().and_then(|j| j.take()) {
            run.job = None;
            match done.and_then(|made| made) {
                Ok(made) => made.into_iter().for_each(|(lang, made)| run.plan.add_machine(&session.prj, &lang, made)),
                Err(error) => out.errors.push(error),
            }
        }
    }
    if c.apply {
        match apply_run(session, st) {
            Ok(notice) => out.notice = Some(notice),
            Err(error) => out.errors.push(error),
        }
    }
    if c.discard {
        st.run = None;
    }
}

/// Works out a run with the arguments of `run_translation`: the system dictionary at once, the translator beside the
/// window.
pub fn start_run(session: &Session, args: &Map<String, Value>, t: Option<&Translator>, ctx: &egui::Context) -> Result<PreviewRun, String> {
    let (prj, a) = (&session.prj, openecraft_api::Args(args));
    let langs = match a.str("language").map(str::trim).filter(|l| !l.is_empty()) {
        Some(l) => vec![normalize_code(l).filter(|l| prj.languages.targets.contains(l)).ok_or_else(|| tr_fmt!("{} is not a target language of the project", l))?],
        None => prj.languages.targets.clone(),
    };
    let plan = Run::from_system(prj, &langs, openecraft_core::exporters::missing_words::scope(prj, &a)?);
    let asks: Vec<(String, Vec<String>)> = t.iter().flat_map(|_| langs.iter().map(|l| (l.clone(), plan.open(prj, l)))).filter(|(_, lines)| !lines.is_empty()).collect();
    let job = t.filter(|_| !asks.is_empty()).map(|t| {
        let (t, source) = (t.clone(), prj.languages.source.clone());
        Job::start(tr("Machine translation").to_string(), ctx, move || asks.into_iter().map(|(lang, lines)| t.translate(&lines, &source, &lang).map(|made| (lang, made))).collect())
    });
    Ok(PreviewRun { plan, job })
}

/// Applies the run shown as one undo step named `run_translation`; gives the message.
pub fn apply_run(session: &mut Session, st: &mut LanguagesUi) -> Result<String, String> {
    let Some(run) = st.run.as_ref().filter(|r| r.job.is_none()) else { return Err(tr("There is nothing to apply").to_string()) };
    let n = super::edit_step(session, openecraft_api::builtin::languages::RUN, |prj| run.plan.apply(prj))?;
    st.run = None;
    Ok(tr_fmt!("{} translations taken into the dictionary", n))
}

/// The list of the texts that are not translated: each with a button that takes it off, and the field of a new one.
fn keep_list(ui: &mut egui::Ui, st: &mut LanguagesUi, langs: &translation::Languages, steps: &mut Vec<Step>) {
    egui::CollapsingHeader::new(tr_fmt!("Texts that are not translated ({})", langs.keep.len())).id_salt("languages_keep").show(ui, |ui| {
        ui.weak(tr("Product names, type numbers and the like: they stay as they are in every language and are not listed as missing. %0 to %99 stand for numbers."));
        egui::ScrollArea::vertical().id_salt("languages_keep_list").max_height(120.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for text in langs.keep.keys() {
                    let menu = row_menu::begin(ui, ("kept", text)).named(text);
                    let mut parts = row_menu::label(ui, RichText::new(text).strong());
                    let translate = icons::button(ui, Icon::Close, tr("Translate this text again"));
                    if translate.clicked() {
                        steps.push(Step::Unkeep(text.clone()));
                    }
                    parts.push(translate.rect);
                    menu.end_at(ui, &parts);
                }
            });
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.new_keep).hint_text(tr("e.g. OEC-%0")).desired_width(160.0));
            let new = st.new_keep.trim();
            let free = !new.is_empty() && !langs.keep.contains_key(new);
            if ui.add_enabled_ui(free, |ui| icons::text_button(ui, Icon::Plus, tr("Add"))).inner.clicked() {
                steps.push(Step::Keep(new.to_string()));
            }
        });
    });
}

/// What is translated: the kinds of texts and the types of pages, each with a check mark.
fn extent_choice(ui: &mut egui::Ui, session: &Session, steps: &mut Vec<Step>) {
    let prj = &session.prj;
    let off = prj.languages.skip_texts.len() + prj.languages.skip_pages.len();
    let title = if off == 0 { tr("What is translated").to_string() } else { tr_fmt!("What is translated ({} switched off)", off) };
    egui::CollapsingHeader::new(title).id_salt("languages_extent").show(ui, |ui| {
        ui.weak(tr("What is not checked stays in the source language everywhere and is not listed as missing. Its translations stay in the dictionary."));
        let mut choices = |ui: &mut egui::Ui, title: &str, list: Vec<Choice>, step: fn(String, bool) -> Step| {
            ui.label(RichText::new(title).strong());
            ui.horizontal_wrapped(|ui| {
                for mut c in list {
                    if ui.checkbox(&mut c.on, &c.title).changed() {
                        steps.push(step(c.key, c.on));
                    }
                }
            });
        };
        choices(ui, tr("Texts"), extent::text_kinds(prj), Step::TextKind);
        choices(ui, tr("Texts on pages of the type"), extent::page_kinds(prj), Step::PageType);
    });
}

/// The dictionary as a grid without the texts that are not translated (a right click on a line puts it on their list): a
/// column per language, the lines the filter and the untranslated choice keep; an edit of
/// a machine translation marks it reviewed. A translation that names a placeholder its line lacks stays in its field
/// while that has the focus and is refused with the message it gives when the field is left.
fn dictionary_grid(ui: &mut egui::Ui, st: &LanguagesUi, langs: &mut openecraft_core::translation::Languages, steps: &mut Vec<Step>) -> Vec<String> {
    let mut refused = Vec::new();
    let untranslated: Option<BTreeSet<String>> = st.untranslated.as_ref().map(|l| langs.dictionary.keys().filter(|line| langs.lookup(line, l).is_none()).cloned().collect());
    let kept: BTreeSet<String> = langs.dictionary.keys().filter(|line| langs.keeps(line)).cloned().collect();
    let filter = st.filter.to_lowercase();
    let targets = langs.targets.clone();
    let keys: Vec<String> = langs.dictionary.iter()
        .filter(|(line, tr_map)| {
            !kept.contains(*line)
                && (filter.is_empty() || line.to_lowercase().contains(&filter) || tr_map.values().any(|t| t.to_lowercase().contains(&filter)))
                && untranslated.as_ref().is_none_or(|open| open.contains(*line))
        })
        .map(|(line, _)| line.clone())
        .collect();
    let mut cols = vec![Column::new("source", language_name(&langs.source))];
    for l in &targets {
        cols.push(Column::new(format!("lang:{l}"), language_name(l)));
    }
    let mut table = Table::new(ui, "dictionary", &cols);
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            if col == 0 {
                keys.iter().take(500).map(String::as_str).collect()
            } else if let Some(l) = targets.get(col - 1) {
                keys.iter().take(500).map(|k| langs.dictionary.get(k).and_then(|m| m.get(l)).map_or("", String::as_str)).collect()
            } else {
                Vec::new()
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        if col == 0 {
            table.fit_content(ui, col, keys.iter().map(String::as_str));
        } else if let Some(l) = targets.get(col - 1) {
            table.fit_content(ui, col, keys.iter().map(|k| langs.dictionary.get(k).and_then(|m| m.get(l)).map_or("", String::as_str)));
        }
    }
    let mut order: Vec<usize> = (0..keys.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| {
                if sort.column == 0 {
                    keys[i].as_str()
                } else if let Some(l) = targets.get(sort.column - 1) {
                    langs.dictionary.get(&keys[i]).and_then(|m| m.get(l)).map_or("", String::as_str)
                } else {
                    ""
                }
            };
            sort.compare(cell(a), cell(b))
        });
    }
    table.hold_order(ui, &mut order);
    table.show(ui, order.len(), |_, _| {}, |_, mut row| {
        let line = &keys[order[row.index()]];
        row.col(|ui| {
            ui.add(egui::Label::new(line.as_str()).truncate().sense(egui::Sense::click())).on_hover_text(line.as_str()).context_menu(|ui| {
                if ui.button(tr("Do not translate")).clicked() {
                    steps.push(Step::Keep(line.clone()));
                }
            });
        });
        for l in &targets {
            row.col(|ui| {
                let id = egui::Id::unique(("dictionary_edit", line, l));
                let typed = ui.data(|d| d.get_temp::<String>(id));
                let wrong = typed.as_ref().and_then(|t| translation::placeholders::check(line, t).err());
                let mut value = typed.unwrap_or_else(|| langs.dictionary.get(line).and_then(|m| m.get(l)).cloned().unwrap_or_default());
                let machine = langs.machine.get(line).is_some_and(|m| m.contains(l));
                let w = ui.available_width().max(40.0);
                let mut edit = egui::TextEdit::singleline(&mut value).id(id).desired_width(w);
                if wrong.is_some() {
                    edit = edit.text_color(crate::style::error());
                } else if machine {
                    edit = edit.text_color(crate::style::warning());
                }
                let resp = ui.add(edit);
                let resp = if let Some(e) = &wrong { resp.on_hover_text(e) } else if machine { resp.on_hover_text(tr("Machine translation: editing it marks it reviewed")) } else { resp };
                if resp.changed() && translation::placeholders::check(line, &value).is_err() {
                    ui.data_mut(|d| d.insert_temp(id, value));
                } else if resp.changed() {
                    ui.data_mut(|d| d.remove_temp::<String>(id));
                    if machine {
                        translation::unmark(&mut langs.machine, line, l);
                    }
                    if let Some(tr_map) = langs.dictionary.get_mut(line) {
                        if value.is_empty() {
                            tr_map.remove(l);
                        } else {
                            tr_map.insert(l.clone(), value);
                        }
                    }
                } else if wrong.is_some() && !resp.has_focus() {
                    ui.data_mut(|d| d.remove_temp::<String>(id));
                    refused.extend(wrong);
                }
            });
        }
    });
    refused
}

/// The languages `after` instead of the project's, as an edit that stays open while the user types: one undo step at
/// the commit after the gesture.
pub fn open_languages(session: &mut Session, after: openecraft_core::translation::Languages) -> Result<(), String> {
    if after == session.prj.languages {
        return Ok(());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::languages(session.prj.languages.clone()), FieldValue::languages(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// Starts `t` on the lines without a translation into `lang`. Only the lines leave the computer, beside the window:
/// a service may take its time.
fn start_machine(session: &Session, t: &Translator, lang: String, ctx: &egui::Context) -> Machine {
    let (lines, source, t, target) = (translation::missing(&session.prj, &lang), session.prj.languages.source.clone(), t.clone(), lang.clone());
    let asked_in = source.clone();
    Machine { lang, source: asked_in, job: Job::start(tr("Machine translation").to_string(), ctx, move || t.translate(&lines, &source, &target)) }
}

/// The target language and the translator a request of the command `machine_translate` names (empty: the first one),
/// checked like the command checks them; the pane translates only into a target language, one job at a time.
fn asked_translator<'a>(session: &Session, st: &LanguagesUi, translators: &'a [Translator], lang: &str, name: &str) -> Result<(String, &'a Translator), String> {
    let t = openecraft_api::builtin::languages::translator(translators, Some(name))?;
    let lang = normalize_code(lang).filter(|l| session.prj.languages.targets.contains(l)).ok_or_else(|| tr_fmt!("{} is not a target language of the project", lang))?;
    if st.machine.is_some() {
        return Err(tr("A machine translation is already running").to_string());
    }
    Ok((lang, t))
}

/// Fills the translations a machine `made` from `source` into `lang` as one undo step (`fill_translations`), marked as
/// machine-made, for the lines that are still without one; gives the message. Another source language or a language
/// that is no longer a target (the project changed or another one was opened meanwhile) is refused with the reason
/// and changes nothing.
pub fn machine_fill(session: &mut Session, lang: &str, source: &str, made: &BTreeMap<String, String>) -> Result<String, String> {
    let mut n = 0;
    edit_copy(session, "fill_translations", |prj| {
        if prj.languages.source != source {
            return Err(tr("The source language changed meanwhile").to_string());
        }
        if !prj.languages.targets.iter().any(|t| t == lang) {
            return Err(tr("The target languages changed meanwhile").to_string());
        }
        let open: BTreeSet<String> = translation::missing(prj, lang).into_iter().collect();
        let made: BTreeMap<String, String> = made.iter().filter(|(line, _)| open.contains(*line)).map(|(l, t)| (l.clone(), t.clone())).collect();
        n = translation::fill(prj, lang, &made).0;
        Ok(())
    })?;
    Ok(tr_fmt!("{} machine translations into {} to review", n, language_name(lang)))
}

/// Runs the click `step` as one undo step named like the click did before (`edit_languages`, `collect_translations`,
/// `remove_unused_translations`; `add_do_not_translate` and `remove_do_not_translate` like the commands); gives the message of a dictionary step. A language that was added or removed
/// meanwhile is refused with the reason and changes nothing; the field of a new language keeps its text then.
pub fn languages_step(session: &mut Session, st: &mut LanguagesUi, step: Step) -> Result<Option<String>, String> {
    match step {
        Step::AddTarget(code) => {
            edit_copy(session, "edit_languages", |prj| {
                if code == prj.languages.source || prj.languages.targets.contains(&code) {
                    return Err(tr("The target languages changed meanwhile").to_string());
                }
                prj.languages.targets.push(code);
                Ok(())
            })?;
            st.new_lang.clear();
            Ok(None)
        }
        Step::RemoveTarget(code) => edit_copy(session, "edit_languages", |prj| {
            if !prj.languages.targets.contains(&code) {
                return Err(tr("The target languages changed meanwhile").to_string());
            }
            prj.languages.targets.retain(|x| *x != code);
            prj.languages.retain_display();
            Ok(())
        })
        .map(|()| None),
        Step::Display(display) => edit_copy(session, "set_project_languages", |prj| {
            prj.languages.display = display;
            prj.languages.retain_display();
            Ok(())
        })
        .map(|()| None),
        Step::DeleteLanguage(code) => {
            let n = super::edit_step(session, "remove_project_language", |prj| {
                if !prj.languages.targets.contains(&code) {
                    return Err(tr("The target languages changed meanwhile").to_string());
                }
                Ok(translation::remove_language(prj, &code))
            })?;
            Ok(Some(tr_fmt!("{} translations into {} removed", n, language_name(&code))))
        }
        Step::Keep(text) => {
            edit_copy(session, "add_do_not_translate", |prj| {
                prj.languages.add_keep(&text);
                Ok(())
            })?;
            if st.new_keep.trim() == text {
                st.new_keep.clear();
            }
            Ok(None)
        }
        Step::Unkeep(text) => edit_copy(session, "remove_do_not_translate", |prj| {
            prj.languages.remove_keep(&text);
            Ok(())
        })
        .map(|()| None),
        Step::TextKind(key, on) => edit_copy(session, "set_translation_extent", |prj| {
            prj.languages.translate_texts(&key, on);
            Ok(())
        })
        .map(|()| None),
        Step::PageType(key, on) => edit_copy(session, "set_translation_extent", |prj| {
            prj.languages.translate_pages(&key, on);
            Ok(())
        })
        .map(|()| None),
        Step::Collect => {
            let mut n = 0;
            edit_copy(session, "collect_translations", |prj| {
                n = translation::collect(prj);
                Ok(())
            })?;
            Ok(Some(tr_fmt!("{} new texts in the dictionary", n)))
        }
        Step::RemoveUnused => {
            let mut n = 0;
            edit_copy(session, "remove_unused_translations", |prj| {
                n = translation::remove_unused(prj);
                Ok(())
            })?;
            Ok(Some(tr_fmt!("{} unused entries removed", n)))
        }
    }
}

/// The text with its last line put in place of `line`, the indent kept: what a chosen suggestion makes of a field.
pub fn with_last_line(text: &str, line: &str) -> String {
    let (head, last) = text.rsplit_once('\n').map_or(("", text), |(h, l)| (h, l));
    let indent = &last[..last.len() - last.trim_start().len()];
    if text.contains('\n') { format!("{head}\n{indent}{line}") } else { format!("{indent}{line}") }
}

/// The lines of the dictionaries that match the last line of a translatable text field, in a popup under it while
/// the field has the keyboard (or the pointer is on the popup), at least two letters typed. Gives the text of the
/// field and the suggestion clicked. Only the dictionaries are read: nothing leaves the computer while typing.
pub fn suggestion_popup(field: &egui::Response, prj: &crate::session::Prj, text: &str) -> Option<(String, translation::Suggestion)> {
    let id = egui::Popup::default_response_id(field);
    let on_popup = field.ctx.read_response(id).is_some_and(|r| r.contains_pointer());
    let typed = text.rsplit('\n').next().unwrap_or_default().trim();
    if !(field.has_focus() || on_popup) || typed.chars().count() < 2 {
        return None;
    }
    let sizes = (prj.languages.dictionary.len(), translation::with_system(|d| d.len()));
    let cache = id.with("found");
    let before: Option<Found> = field.ctx.data(|d| d.get_temp(cache));
    let found = match before {
        Some(b) if b.typed == typed && b.generation == prj.generation() && b.sizes == sizes => b.found,
        before => {
            let found = found_now(prj, typed, sizes, before);
            field.ctx.data_mut(|d| d.insert_temp(cache, found.clone()));
            found.found
        }
    };
    // A line typed in full whose translations the project has all already offers nothing.
    let found: Vec<translation::Suggestion> = found
        .iter()
        .filter(|&s| s.text != typed || s.translations.keys().any(|l| prj.languages.lookup(&s.text, l).is_none()))
        .cloned()
        .collect();
    if found.is_empty() {
        return None;
    }
    let mut chosen = None;
    egui::Popup::from_response(field).id(id).open(true).close_behavior(egui::PopupCloseBehavior::IgnoreClicks).width(field.rect.width()).show(|ui| {
        for s in found {
            ui.horizontal(|ui| {
                if ui.selectable_label(false, &s.text).clicked() {
                    chosen = Some((with_last_line(text, &s.text), s.clone()));
                }
                ui.weak(s.translations.iter().map(|(l, t)| format!("{l}: {t}")).collect::<Vec<_>>().join(", "));
            });
        }
    });
    chosen
}

/// The suggestions of a field for its typed text, kept between frames: worked out again when the text or the project
/// changed, and for a longer text only among the lines the shorter one matched while the dictionaries kept their size.
#[derive(Clone)]
struct Found {
    typed: String,
    generation: u64,
    sizes: (usize, usize),
    lines: std::sync::Arc<Vec<String>>,
    found: std::sync::Arc<Vec<translation::Suggestion>>,
}

/// The [`Found`] of `typed`, narrowed from `before` where it can.
fn found_now(prj: &crate::session::Prj, typed: &str, sizes: (usize, usize), before: Option<Found>) -> Found {
    let within = before.filter(|b| b.sizes == sizes && typed.to_lowercase().contains(&b.typed.to_lowercase()));
    let (found, lines) = translation::suggestions_within(prj, typed, 8, within.as_ref().map(|b| b.lines.as_slice()));
    Found { typed: typed.to_string(), generation: prj.generation(), sizes, lines: std::sync::Arc::new(lines), found: std::sync::Arc::new(found) }
}

#[cfg(test)]
mod tests;
