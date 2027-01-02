//! Project language commands: source and target languages of the project texts and the
//! translation dictionary. Output per language: `export` with `language`.

use crate::params::{optional, param, Args, Kind, Param};
use crate::{Ctx, Info, Plugin, Registry, Translator};
use super::{add_ctx_commands, info, CtxSpec};
use openecraft_core::exporters::missing_words::scope;
use openecraft_core::model::{Project, PropLanguages};
use openecraft_core::translation::extent::{self, Choice};
use openecraft_core::translation::{self, normalize_code, run::Run};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

/// The command that sends the open lines to a translator: a front end with a window runs it beside the window.
pub const MACHINE_TRANSLATE: &str = "machine_translate";

/// The command that translates some pages or the project with the system dictionary and, when it names one, a translator.
pub const RUN: &str = "run_translation";

/// Whether a call of `command` waits for a translator of a plugin, which may ask a service.
pub fn asks_translator(command: &str, args: &Map<String, Value>) -> bool {
    command == MACHINE_TRANSLATE || (command == RUN && args.get("translator").is_some_and(|t| t.as_str().is_none_or(|n| !n.trim().is_empty())))
}

/// The translators of the enabled plugins of a host, kept current by `Plugins`.
pub type Translators = Arc<RwLock<Vec<Translator>>>;

pub struct Languages {
    translators: Translators,
}

impl Languages {
    pub fn new(translators: Translators) -> Languages {
        Languages { translators }
    }
}

impl Plugin for Languages {
    fn info(&self) -> Info {
        info("languages", tr_const!("Languages"), tr_const!("Project languages, dictionary and translations"))
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        add_ctx_commands(reg, CTX_COMMANDS)?;
        let t = self.translators.clone();
        reg.command_ctx(
            MACHINE_TRANSLATE,
            tr_const!("Sends the lines of the project texts without a translation into a language to a translator of a plugin and fills its answers, marked as machine-made"),
            vec![
                param("language", Kind::Str, tr_const!("Target language code")),
                optional("translator", Kind::Str, tr_const!("Name of the translator; empty: the first one")),
            ],
            move |c, a| {
                // The lock is not held while the translator works.
                let list = t.read().map(|l| l.clone()).unwrap_or_default();
                machine_translate(c, a, &list)
            },
        );
        let t = self.translators.clone();
        reg.command_ctx(
            RUN,
            tr_const!("Translates the open texts of some pages, a working section or the project as one undo step: with the system dictionary first, then with the translator it names, whose answers are marked as machine-made; with dry_run it only lists the translations. A text used on other pages too is translated there as well"),
            vec![
                optional("language", Kind::Str, tr_const!("Target language code (default: every target language)")),
                PAGES,
                WORKING_SECTION,
                optional("translator", Kind::Str, tr_const!("Name of the translator of a plugin that gets the texts the system dictionary lacks (default: none, nothing leaves this computer)")),
                optional("dry_run", Kind::Bool, tr_const!("Only list the translations, change nothing")),
            ],
            move |c, a| {
                let list = t.read().map(|l| l.clone()).unwrap_or_default();
                run_translation(c, a, &list)
            },
        );
        Ok(())
    }
}

const PAGES: Param = optional("pages", Kind::Str, tr_const!("Only the texts of these pages and of the devices and cables on them: names and ranges, e.g. 1-3, 5 (default: the whole project)"));
const WORKING_SECTION: Param = optional("working_section", Kind::Str, tr_const!("Only the texts of the pages of this working section (list_working_sections) and of the devices and cables on them"));

/// The commands of the area, run through a [`Ctx`]: those that read take `ctx.project()`, the
/// others change the project as typed ops.
pub static CTX_COMMANDS: &[CtxSpec] = &[
    CtxSpec {
        name: "list_project_languages",
        help: tr_const!("Lists the source and target languages of the project texts with the number of untranslated lines"),
        params: &[],
        run: |c, a| list_languages(c.project(), a),
    },
    CtxSpec {
        name: "list_dictionary",
        help: tr_const!("Lists the translation dictionary of the project texts (source line and translations)"),
        params: &[
            optional("missing", Kind::Str, tr_const!("Only lines without a translation into this language")),
            optional("query", Kind::Str, tr_const!("Text in the line or a translation")),
            optional("machine", Kind::Str, tr_const!("Only lines with a machine-made translation into this language")),
        ],
        run: |c, a| list_dictionary(c.project(), a),
    },
    CtxSpec {
        name: "missing_words",
        help: tr_const!("Lists the lines of the project texts without a translation, for each target language, with the places they are used"),
        params: &[optional("language", Kind::Str, tr_const!("Target language code")), PAGES, WORKING_SECTION],
        run: |c, a| missing_words(c.project(), a),
    },
    CtxSpec {
        name: "suggest_translations",
        help: tr_const!("Lists the lines of the project and system dictionaries that match a typed text, with their translations into the target languages"),
        params: &[
            param("text", Kind::Str, tr_const!("Typed text")),
            optional("limit", Kind::Int, tr_const!("Most lines to list (default 10)")),
        ],
        run: |c, a| suggest(c.project(), a),
    },
    CtxSpec {
        name: "take_system_translations",
        help: tr_const!("Copies the translations of the system dictionary into the project dictionary for the lines missing in a target language"),
        params: &[],
        run: |c, _| c.edit(|prj| {
            let taken = translation::take_system(prj);
            let mut v = list(prj)?;
            v["taken"] = taken.into();
            Ok(v)
        }),
    },
    CtxSpec {
        name: "fill_translations",
        help: tr_const!("Fills lines of the project texts without a translation with the translations of a machine (an agent or a translation service), marked as machine-made until a person sets them"),
        params: &[
            param("language", Kind::Str, tr_const!("Target language code")),
            param("translations", Kind::Object, tr_const!("Translations by line in the source language")),
        ],
        run: fill_translations,
    },
    CtxSpec {
        name: "set_project_languages",
        help: tr_const!("Sets the source language of the project texts and the target languages (ISO 639-1 codes)"),
        params: &[
            optional("source", Kind::Str, tr_const!("Language the project texts are written in, e.g. en")),
            optional("targets", Kind::Str, tr_const!("Target languages separated by commas or blanks, e.g. de, fr")),
            optional("display", Kind::Str, tr_const!("Languages of the project the pages show together, in this order, separated by commas or blanks; empty: the source language alone")),
            optional("separator", Kind::Str, tr_const!("Puts the display languages of a text on one line with this text between them, e.g. \" / \"; empty: one below the other")),
        ],
        run: set_languages,
    },
    CtxSpec {
        name: "set_translation",
        help: tr_const!("Sets the translation of a line of the project texts (empty removes it)"),
        params: &[
            param("text", Kind::Str, tr_const!("Line in the source language")),
            param("language", Kind::Str, tr_const!("Target language code")),
            param("translation", Kind::Str, tr_const!("Translated line")),
        ],
        run: set_translation,
    },
    CtxSpec {
        name: "collect_texts",
        help: tr_const!("Adds all lines of the project texts to the dictionary, optionally removing entries no longer used"),
        params: &[optional("remove_unused", Kind::Bool, tr_const!("Also remove entries the project no longer uses")), PAGES, WORKING_SECTION],
        run: collect_texts,
    },
    CtxSpec {
        name: "remove_project_language",
        help: tr_const!("Removes a target language with all its translations from the project; the lines in the source language stay in the dictionary"),
        params: &[param("language", Kind::Str, tr_const!("Target language code"))],
        run: remove_language,
    },
    CtxSpec {
        name: "list_do_not_translate",
        help: tr_const!("Lists the texts that are not translated"),
        params: &[],
        run: |c, _| Ok(json!(c.project().languages.keep.keys().collect::<Vec<_>>())),
    },
    CtxSpec {
        name: "add_do_not_translate",
        help: tr_const!("Leaves a line of the project texts, such as a product name, as it is in every language: it is no missing word and is not sent to a translator"),
        params: &[param("text", Kind::Str, KEPT_TEXT)],
        run: |c, a| keep(c, "added", |l| l.add_keep(a.req("text"))),
    },
    CtxSpec {
        name: "remove_do_not_translate",
        help: tr_const!("Takes a line off the list of the texts that are not translated"),
        params: &[param("text", Kind::Str, KEPT_TEXT)],
        run: |c, a| keep(c, "removed", |l| l.remove_keep(a.req("text"))),
    },
    CtxSpec {
        name: "translation_extent",
        help: tr_const!("Lists the kinds of texts and the types of pages of the project and whether they are translated"),
        params: &[],
        run: |c, _| Ok(extent_list(c.project())),
    },
    CtxSpec {
        name: "set_translation_extent",
        help: tr_const!("Switches the translation of kinds of texts or of the texts on pages of a type on or off (translation_extent lists them): a text switched off stays as it is in every language, is no missing word and is not sent to a translator"),
        params: &[
            optional("text_kinds", Kind::Str, tr_const!("Kinds of texts separated by commas or blanks, e.g. symbol.function_text, text.text")),
            optional("page_types", Kind::Str, tr_const!("Keys of page types separated by commas or blanks, e.g. graphic, cover")),
            param("translate", Kind::Bool, tr_const!("Whether they are translated")),
        ],
        run: set_extent,
    },
];

const KEPT_TEXT: &str = tr_const!("Line in the source language; %0 to %99 stand for numbers");

fn code(raw: &str) -> Result<String, String> {
    normalize_code(raw).ok_or_else(|| tr_fmt!("Not a language code: {}", raw))
}

pub fn list(prj: &Project) -> Result<Value, String> {
    let targets: Vec<Value> = translation::missing_counts(prj).into_iter().map(|(l, n)| json!({ "code": l, "untranslated": n })).collect();
    Ok(json!({ "source": prj.languages.source, "targets": targets, "display": prj.languages.display, "separator": prj.languages.separator, "dictionary_entries": prj.languages.dictionary.len() }))
}

fn list_languages(prj: &Project, _: &Args) -> Result<Value, String> {
    list(prj)
}

fn set_languages(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let codes = |name: &str| a.str(name).map(|t| crate::builtin::common::words(t).into_iter().map(code).collect::<Result<Vec<_>, _>>()).transpose();
        let source = a.str("source").map(code).transpose()?;
        let (targets, display) = (codes("targets")?, codes("display")?);
        if let Some(src) = source {
            prj.languages.source = src;
        }
        if let Some(mut t) = targets {
            t.dedup();
            prj.languages.targets = t;
        }
        let src = prj.languages.source.clone();
        prj.languages.targets.retain(|l| *l != src);
        if let Some(chosen) = display {
            let all = prj.languages.all();
            if let Some(l) = chosen.iter().find(|l| !all.contains(l)) {
                return Err(tr_fmt!("{} is not a language of the project", l));
            }
            prj.languages.display.clear();
            for l in chosen {
                if !prj.languages.display.contains(&l) {
                    prj.languages.display.push(l);
                }
            }
        }
        prj.languages.retain_display();
        if let Some(s) = a.str("separator") {
            prj.languages.separator = s.to_string();
        }
        list(prj)
    })
}

/// Help of the parameter [`text_languages`] reads.
pub const TEXT_LANGUAGES: &str = tr_const!("Languages shown: source (as the project says: its display languages), stacked, side_by_side, neutral, a language code, dialog (the language of the user interface) or display1 to display5 (a display language)");

/// The languages a text shows, from the parameter `languages`.
pub fn text_languages(raw: &str) -> PropLanguages {
    let raw = raw.trim();
    match raw.to_ascii_lowercase().as_str() {
        "" | "source" => PropLanguages::Source,
        "stacked" => PropLanguages::Stacked,
        "side_by_side" => PropLanguages::SideBySide,
        "neutral" => PropLanguages::Neutral,
        l if l == translation::DIALOG || translation::DISPLAY.contains(&l) => PropLanguages::One(l.into()),
        _ => PropLanguages::One(raw.into()),
    }
}

/// What [`text_languages`] reads as `l`.
pub fn text_languages_name(l: &PropLanguages) -> &str {
    match l {
        PropLanguages::Source => "source",
        PropLanguages::Stacked => "stacked",
        PropLanguages::SideBySide => "side_by_side",
        PropLanguages::Neutral => "neutral",
        PropLanguages::One(code) => code,
    }
}

fn list_dictionary(prj: &Project, a: &Args) -> Result<Value, String> {
    let missing = a.str("missing").map(code).transpose()?;
    let machine = a.str("machine").map(code).transpose()?;
    let query = a.str("query").unwrap_or_default().to_lowercase();
    let entries: Vec<Value> = prj
        .languages
        .dictionary
        .iter()
        .filter(|(line, t)| query.is_empty() || line.to_lowercase().contains(&query) || t.values().any(|v| v.to_lowercase().contains(&query)))
        .filter(|(line, _)| missing.as_ref().is_none_or(|l| prj.languages.lookup(line, l).is_none()))
        .filter(|(line, _)| machine.as_ref().is_none_or(|l| prj.languages.is_machine(line, l)))
        .map(|(line, t)| {
            let translations: Map<String, Value> = t.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect();
            let made: Vec<&String> = prj.languages.machine.get(line).into_iter().flatten().collect();
            json!({ "text": line, "translations": translations, "machine": made })
        })
        .collect();
    Ok(Value::Array(entries))
}

fn suggest(prj: &Project, a: &Args) -> Result<Value, String> {
    let limit = usize::try_from(a.int("limit").unwrap_or(10)).unwrap_or(0);
    Ok(Value::Array(
        translation::suggestions(prj, a.req("text"), limit)
            .into_iter()
            .map(|s| json!({ "text": s.text, "translations": s.translations, "system": s.system }))
            .collect(),
    ))
}

/// The missing-word query of each target language (or of `language`).
fn missing_words(prj: &Project, a: &Args) -> Result<Value, String> {
    let only = a.str("language").map(code).transpose()?;
    let scope = scope(prj, a)?;
    let langs = prj.languages.targets.iter().filter(|l| only.as_ref().is_none_or(|o| o == *l));
    Ok(Value::Array(
        langs
            .map(|l| {
                let words: Vec<Value> = translation::missing_words_in(prj, l, scope.as_ref())
                    .into_iter()
                    .map(|m| json!({ "text": m.text, "system": m.system, "elsewhere": m.elsewhere, "places": m.places.iter().map(|p| json!({ "kind": p.kind, "page": p.page, "object": p.object, "field": p.field })).collect::<Vec<_>>() }))
                    .collect();
                json!({ "language": l, "words": words })
            })
            .collect(),
    ))
}

fn set_translation(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    ctx.edit(|prj| {
        let lang = code(a.req("language"))?;
        if lang == prj.languages.source {
            return Err(tr_fmt!("{} is the source language", lang));
        }
        if !prj.languages.targets.contains(&lang) {
            prj.languages.targets.push(lang.clone());
        }
        translation::placeholders::check(a.req("text"), a.req("translation"))?;
        translation::set(prj, a.req("text"), &lang, a.req("translation"));
        list(prj)
    })
}

fn fill_translations(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let lang = code(a.req("language"))?;
    let bad = || tr("The translations are an object of lines and texts").to_string();
    let mut made = std::collections::BTreeMap::new();
    for (line, t) in a.value("translations").and_then(Value::as_object).ok_or_else(bad)? {
        let t = t.as_str().ok_or_else(bad)?;
        translation::placeholders::check(line, t)?;
        made.insert(line.clone(), t.to_string());
    }
    fill(ctx, &lang, &made)
}

/// Fills `made` into `lang` as one step: the answer of `list` with how many lines were filled and skipped.
fn fill(ctx: &mut Ctx, lang: &str, made: &BTreeMap<String, String>) -> Result<Value, String> {
    ctx.edit(|prj| {
        if lang == prj.languages.source {
            return Err(tr_fmt!("{} is the source language", lang));
        }
        if !prj.languages.targets.iter().any(|t| t == lang) {
            prj.languages.targets.push(lang.to_string());
        }
        let (filled, skipped) = translation::fill(prj, lang, made);
        let mut v = list(prj)?;
        v["filled"] = filled.into();
        v["skipped"] = skipped.into();
        Ok(v)
    })
}

/// The translator `name` of `list`, or the first one.
pub fn translator<'a>(list: &'a [Translator], name: Option<&str>) -> Result<&'a Translator, String> {
    match name.filter(|n| !n.is_empty()) {
        Some(n) => list.iter().find(|t| t.name == n).ok_or_else(|| tr_fmt!("Unknown translator: {}", n)),
        None => list.first().ok_or_else(|| tr("No plugin offers a translator").to_string()),
    }
}

fn machine_translate(ctx: &mut Ctx, a: &Args, list: &[Translator]) -> Result<Value, String> {
    let lang = code(a.req("language"))?;
    let t = translator(list, a.str("translator"))?;
    let prj = ctx.project();
    if lang == prj.languages.source {
        return Err(tr_fmt!("{} is the source language", lang));
    }
    let lines = translation::missing(prj, &lang);
    let made = if lines.is_empty() { BTreeMap::new() } else { t.translate(&lines, &prj.languages.source, &lang)? };
    let mut v = fill(ctx, &lang, &made)?;
    v["translator"] = t.name.clone().into();
    Ok(v)
}

fn run_translation(ctx: &mut Ctx, a: &Args, list: &[Translator]) -> Result<Value, String> {
    let prj = ctx.project();
    let langs = match a.str("language").map(code).transpose()? {
        Some(l) if prj.languages.targets.contains(&l) => vec![l],
        Some(l) => return Err(tr_fmt!("{} is not a target language of the project", l)),
        None => prj.languages.targets.clone(),
    };
    let t = a.str("translator").map(str::trim).filter(|n| !n.is_empty()).map(|n| translator(list, Some(n))).transpose()?;
    let mut run = Run::from_system(prj, &langs, scope(prj, a)?);
    if let Some(t) = t {
        for lang in &langs {
            let lines = run.open(prj, lang);
            if !lines.is_empty() {
                run.add_machine(prj, lang, t.translate(&lines, &prj.languages.source, lang)?);
            }
        }
    }
    let open: Map<String, Value> = langs.iter().map(|l| (l.clone(), run.open(prj, l).len().into())).collect();
    let dry_run = a.flag("dry_run");
    if !dry_run && !run.lines.is_empty() {
        ctx.edit(|prj| run.apply(prj))?;
    }
    let lines: Vec<Value> = run.lines.iter().map(|l| json!({ "language": l.language, "text": l.text, "translation": l.translation, "machine": l.machine, "elsewhere": l.elsewhere })).collect();
    Ok(json!({ "dry_run": dry_run, "translations": lines, "open": open }))
}

fn remove_language(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let lang = code(a.req("language"))?;
    let langs = &ctx.project().languages;
    if lang == langs.source {
        return Err(tr_fmt!("{} is the source language", lang));
    }
    // The translations of a language taken off the targets before may still be there.
    if !langs.targets.contains(&lang) && !langs.dictionary.values().any(|t| t.contains_key(&lang)) {
        return Err(tr_fmt!("{} is not a language of the project", lang));
    }
    ctx.edit(|prj| {
        let removed = translation::remove_language(prj, &lang);
        let mut v = list(prj)?;
        v["removed"] = removed.into();
        Ok(v)
    })
}

/// Changes the list of the texts that are not translated by `f`: the answer of `list` with the count `f` gives as `key`.
fn keep(ctx: &mut Ctx, key: &str, f: impl FnOnce(&mut translation::Languages) -> usize) -> Result<Value, String> {
    ctx.edit(|prj| {
        let n = f(&mut prj.languages);
        let mut v = list(prj)?;
        v[key] = n.into();
        Ok(v)
    })
}

fn extent_list(prj: &Project) -> Value {
    let list = |choices: Vec<Choice>| choices.into_iter().map(|c| json!({ "key": c.key, "title": c.title, "translated": c.on })).collect::<Vec<_>>();
    json!({ "text_kinds": list(extent::text_kinds(prj)), "page_types": list(extent::page_kinds(prj)) })
}

fn set_extent(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let on = a.flag("translate");
    let keys = |name: &str| a.str(name).map(crate::builtin::common::words).unwrap_or_default();
    let (texts, pages) = (keys("text_kinds"), keys("page_types"));
    if texts.is_empty() && pages.is_empty() {
        return Err(tr("Name a kind of text or a page type").to_string());
    }
    let prj = ctx.project();
    // What is gone from the project by now can still be switched on again.
    let known = |choices: Vec<Choice>, key: &str| on || choices.iter().any(|c| c.key == key);
    if let Some(key) = texts.iter().find(|k| !known(extent::text_kinds(prj), k)) {
        return Err(tr_fmt!("Unknown kind of text: {}", key));
    }
    if let Some(key) = pages.iter().find(|k| !known(extent::page_kinds(prj), k)) {
        return Err(tr_fmt!("Unknown page type: {}", key));
    }
    ctx.edit(|prj| {
        texts.iter().for_each(|k| prj.languages.translate_texts(k, on));
        pages.iter().for_each(|k| prj.languages.translate_pages(k, on));
        Ok(extent_list(prj))
    })
}

fn collect_texts(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let scope = scope(ctx.project(), a)?;
    ctx.edit(|prj| {
        let added = translation::collect_in(prj, scope.as_ref());
        let removed = if a.flag("remove_unused") { translation::remove_unused(prj) } else { 0 };
        let mut v = list(prj)?;
        v["added"] = added.into();
        v["removed"] = removed.into();
        Ok(v)
    })
}

#[cfg(test)]
mod tests;
