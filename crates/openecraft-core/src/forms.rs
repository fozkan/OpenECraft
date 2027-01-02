//! Forms: title blocks and report forms. A title block is a list of lines,
//! rectangles and texts with placeholders (`{project}`, `{page}`, `{sheet}` …) that
//! is drawn into the title block area at the bottom of a page. Companies define their
//! own title blocks and share them as files; report forms choose the columns, their
//! order and the rows per report page.

use openecraft_i18n::{tr, tr_const, tr_fmt};
use crate::geom::{p, P};
use crate::model::standards::scheme_key;
use crate::model::{PageKind, Project, ReportId};
use crate::params::Text;
use crate::properties::{self, Object};
use crate::render::{Draw, Ink, VAnchor};
use crate::table::{header_matches, Table};
use crate::symbols::Anchor;
use crate::translation::extent;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;
pub use crate::graphics::{fitted_image, picture, picture_id};
pub use crate::model::forms::PLACEHOLDERS;
pub use crate::model::forms::{
    Aggregate, FilterOp, Form, FormItem, FormLayout, Forms, LevelKey, Picture, ReportColumn, ReportDef, ReportForm, ReportRoot, ReportScheme, ReportSort, RowFilter, Show, SortKey, Stamp, ViewDef, ViewInput,
    ViewLevel,
};

/// Size of the title block area (origin at its top left corner).
pub const AREA_W: f32 = crate::frame::TITLE_W;
pub const AREA_H: f32 = crate::frame::TITLE_H;

pub const STANDARD: &str = "Standard";
pub const COMPACT: &str = "Compact";
pub const NONE: &str = "None";

/// Page types of the conditions of elements and of the title blocks by page type:
/// (key, title).
pub const PAGE_TYPES: [(&str, &str); 10] = [
    ("schematic", tr_const!("Schematic")),
    ("cover", tr_const!("Cover")),
    ("report", tr_const!("Report")),
    ("mounting", tr_const!("Mounting")),
    ("drilling", tr_const!("Drilling pattern")),
    ("overview", tr_const!("Overview")),
    ("graphic", tr_const!("Graphics")),
    ("document", tr_const!("Document")),
    ("installation_plan", tr_const!("Installation plan")),
    ("model_view", tr_const!("Model view")),
];

/// Key of the page type of a page kind (`PAGE_TYPES`).
pub fn page_type(kind: PageKind) -> &'static str {
    crate::model::page_types::key_of(kind)
}

/// File format for exchanging title blocks, report schemes, report definitions and plot frames (also the
/// company's form library on the parts server, `openecraft_parts::api::FORMS_LIBRARY`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormLibrary {
    pub title_blocks: Vec<Form>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub schemes: Vec<ReportScheme>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub report_defs: Vec<ReportDef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<crate::model::frame::PlotFrame>,
}

impl FormLibrary {
    pub fn from_json(text: &str) -> Result<FormLibrary, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    /// The project's own title blocks, report schemes, report definitions and plot frames.
    pub fn of(prj: &Project) -> FormLibrary {
        FormLibrary { title_blocks: prj.forms.title_blocks.clone(), schemes: prj.forms.schemes.clone(), report_defs: prj.forms.report_defs.clone(), frames: prj.forms.frames.clone() }
    }

    pub fn is_empty(&self) -> bool {
        self.title_blocks.is_empty() && self.schemes.is_empty() && self.report_defs.is_empty() && self.frames.is_empty()
    }
}

/// What [`merge`] took: the numbers of title blocks, report schemes, report definitions and plot frames, and the
/// names (report schemes: `<report>/<name>`) of the items it left out because a standard of the project shadows them
/// ([`Project::shadowed`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Merged {
    pub title_blocks: usize,
    pub schemes: usize,
    pub report_defs: usize,
    pub frames: usize,
    pub shadowed: Vec<String>,
}

/// Adds the title blocks, report schemes, report definitions and plot frames of a library to the
/// project; ones with the same name (schemes: of the same report) are replaced. One
/// a standard of the project shadows is left out (and named), the rest is taken.
pub fn merge(prj: &mut Project, lib: FormLibrary) -> Merged {
    let mut n = Merged::default();
    for f in lib.frames {
        if prj.shadowed("plot_frame", &f.name).is_some() {
            n.shadowed.push(f.name);
        } else if crate::frame::set(prj, f).is_ok() {
            n.frames += 1;
        }
    }
    for f in lib.title_blocks {
        if prj.shadowed("title_block", &f.name).is_some() {
            n.shadowed.push(f.name);
            continue;
        }
        n.title_blocks += 1;
        match prj.forms.title_blocks.iter_mut().find(|x| x.name == f.name) {
            Some(x) => *x = f,
            None => prj.forms.title_blocks.push(f),
        }
    }
    for s in lib.schemes {
        let key = scheme_key(s.kind, &s.name);
        if prj.shadowed("report_scheme", &key).is_some() {
            n.shadowed.push(key);
            continue;
        }
        n.schemes += 1;
        match prj.forms.schemes.iter_mut().find(|x| x.name == s.name && x.kind == s.kind) {
            Some(x) => *x = s,
            None => prj.forms.schemes.push(s),
        }
    }
    for d in lib.report_defs {
        if prj.shadowed("report_definition", &d.name).is_some() {
            n.shadowed.push(d.name);
            continue;
        }
        n.report_defs += 1;
        match prj.forms.report_defs.iter_mut().find(|x| x.name == d.name) {
            Some(x) => *x = d,
            None => prj.forms.report_defs.push(d),
        }
    }
    n
}

/// Report form of a report: the scheme of that name, otherwise the report's form, each as the project's standards
/// have it.
pub fn report_form<'a>(prj: &'a Project, kind: impl Into<ReportId>, scheme: &str) -> Option<&'a ReportForm> {
    let kind = kind.into();
    let named = if scheme.is_empty() { None } else { prj.library_report_scheme(kind, scheme) };
    named.map(|s| &s.form).or_else(|| prj.library_report_form(kind))
}

/// The places that choose a scheme of the report `kind` by name: its report blocks and report pages (also those
/// of inactive options).
fn scheme_refs(prj: &mut Project, kind: ReportId) -> impl Iterator<Item = &mut String> {
    let pages = prj.pages.iter_mut().filter(move |p| p.kind == PageKind::Report(kind)).chain(prj.model_options.switched_off_pages_mut()).filter(move |p| p.kind == PageKind::Report(kind)).filter_map(|p| p.report.as_mut().map(|r| &mut r.scheme));
    prj.report_blocks.iter_mut().filter(move |b| b.kind == kind).map(|b| &mut b.scheme).chain(pages)
}

/// The report scheme a device or cable has of its own (`device.report_scheme`, `cable.report_scheme`); empty: none.
pub fn own_scheme(prj: &Project, tag: &str) -> String {
    match prj.cables.iter().any(|c| c.tag == tag) {
        true => properties::get(prj, &Object::Cable(tag.into()), "cable.report_scheme"),
        false => properties::get(prj, &Object::Device(tag.into()), "device.report_scheme"),
    }
}

/// The devices and cables that name the scheme `old` take `new`, unless another report still has a scheme of that
/// name: one name can stand for the schemes of several reports.
fn follow_own_schemes(prj: &mut Project, old: &str, new: &str) {
    if schemes(prj).iter().any(|s| s.name == old) {
        return;
    }
    let device = |tag: &&str| properties::own_device_keys(prj, tag).iter().any(|k| k == "device.report_scheme") && own_scheme(prj, tag) == old;
    let devices = prj.names.keys().map(|t| -> &str { t }).filter(device).map(|tag| (Object::Device(tag.to_string()), "device.report_scheme"));
    let cables = prj.cables.iter().filter(|c| c.own(prj, "cable.report_scheme").is_some_and(|v| v == old)).map(|c| (Object::Cable(c.tag.clone()), "cable.report_scheme"));
    let named: Vec<_> = devices.chain(cables).collect();
    for (object, key) in named {
        properties::put(prj, &object, key, new);
    }
}

/// Renames a scheme of the project together with the report blocks and pages that use it and its pin to General.
/// Refuses, saying why, empty names, names the report already has and a scheme a standard shadows
/// ([`Project::refuse_shadowed`]).
pub fn rename_scheme(prj: &mut Project, kind: impl Into<ReportId>, old: &str, new: &str) -> Result<(), String> {
    let kind = kind.into();
    let new = new.trim();
    if new.is_empty() {
        return Err(tr("The scheme needs a name").into());
    }
    prj.refuse_shadowed("report_scheme", &scheme_key(kind, old))?;
    if prj.library_report_scheme(kind, new).is_some() {
        return Err(tr_fmt!("{} exists already", new));
    }
    let s = prj.forms.schemes.iter_mut().find(|s| s.kind == kind && s.name == old).ok_or_else(|| tr_fmt!("Unknown scheme: {}", old))?;
    s.name = new.to_string();
    prj.move_pin("report_scheme", &scheme_key(kind, old), &scheme_key(kind, new));
    scheme_refs(prj, kind).filter(|r| *r == old).for_each(|r| *r = new.to_string());
    follow_own_schemes(prj, old, new);
    Ok(())
}

/// Deletes the project's scheme `name` of the report `kind`; the report blocks and pages that chose it take the
/// report's form, unless a standard has one of the name, which they take then. Refuses, saying why, when the report
/// has no scheme of that name and for one a standard shadows ([`Project::refuse_shadowed`]).
pub fn delete_scheme(prj: &mut Project, kind: impl Into<ReportId>, name: &str) -> Result<(), String> {
    let kind = kind.into();
    let key = scheme_key(kind, name);
    prj.refuse_shadowed("report_scheme", &key)?;
    let n = prj.forms.schemes.len();
    prj.forms.schemes.retain(|s| !(s.kind == kind && s.name == name));
    if prj.forms.schemes.len() == n {
        return Err(tr_fmt!("Unknown scheme: {}", name));
    }
    prj.drop_general_pin("report_scheme", &key);
    if prj.shadowed("report_scheme", &key).is_none() {
        scheme_refs(prj, kind).filter(|r| *r == name).for_each(String::clear);
        follow_own_schemes(prj, name, "");
    }
    Ok(())
}

/// The places that choose a title block by name: pages (also those of inactive options), page
/// templates and plot frames (also those of the standards), page types and the project default. Of the pages in
/// effect only those that choose `name`.
fn title_block_refs<'a>(prj: &'a mut Project, name: &'a str) -> impl Iterator<Item = &'a mut String> {
    let pages = prj.pages.iter_mut().filter(move |pg| pg.title_block == name).chain(prj.model_options.switched_off_pages_mut()).map(|pg| &mut pg.title_block);
    let templates = prj.page_templates.iter_mut().map(|t| &mut t.title_block);
    let frames = prj.forms.frames.iter_mut().map(|f| &mut f.title_block);
    let types = prj.forms.page_type_title_blocks.values_mut();
    let standards = prj.standards.libraries.values_mut().flat_map(|l| {
        let frames = l.plot_frame.iter_mut().map(|f| &mut f.title_block);
        frames.chain(l.page_template.iter_mut().map(|t| &mut t.title_block))
    });
    pages.chain(templates).chain(frames).chain(standards).chain(types).chain(std::iter::once(&mut prj.forms.default_title_block))
}

/// Renames the project's title block `old` (the first of that name) to `new`, trimmed, together with the places
/// that choose it and its pin to General. Refuses, saying why, empty names, names of title blocks there are, built-in
/// ones too, and one a standard shadows ([`Project::refuse_shadowed`]).
pub fn rename_title_block(prj: &mut Project, old: &str, new: &str) -> Result<(), String> {
    let new = new.trim();
    if new.is_empty() {
        return Err(tr("A title block needs a name").into());
    }
    prj.refuse_shadowed("title_block", old)?;
    if names(prj).iter().any(|n| n == new) {
        return Err(tr_fmt!("{} exists already", new));
    }
    let f = prj.forms.title_blocks.iter_mut().find(|f| f.name == old).ok_or_else(|| tr_fmt!("No title block of the project named {}", old))?;
    f.name = new.to_string();
    prj.move_pin("title_block", old, new);
    title_block_refs(prj, old).filter(|r| *r == old).for_each(|r| *r = new.to_string());
    Ok(())
}

/// Deletes the project's title block `name` (the first of that name); the places that chose it
/// take the default, unless a standard has one of the name, which they take then. False when the
/// project has none of that name; refused for one a standard shadows ([`Project::refuse_shadowed`]).
pub fn delete_title_block(prj: &mut Project, name: &str) -> Result<bool, String> {
    let Some(i) = prj.forms.title_blocks.iter().position(|f| f.name == name) else { return Ok(false) };
    prj.refuse_shadowed("title_block", name)?;
    prj.forms.title_blocks.remove(i);
    prj.drop_general_pin("title_block", name);
    if prj.shadowed("title_block", name).is_none() {
        title_block_refs(prj, name).filter(|r| *r == name).for_each(String::clear);
        prj.forms.page_type_title_blocks.retain(|_, n| !n.is_empty());
    }
    Ok(true)
}

/// The report schemes of the project's standards, General's first.
pub fn schemes(prj: &Project) -> Vec<&ReportScheme> {
    prj.resolved_items("report_scheme", |s| s.report_scheme)
}

/// Names of the schemes of a report.
pub fn scheme_names(prj: &Project, kind: impl Into<ReportId>) -> Vec<String> {
    let kind = kind.into();
    schemes(prj).into_iter().filter(|s| s.kind == kind).map(|s| s.name.clone()).collect()
}

/// The report definitions of the project's standards, General's first.
pub fn report_definitions(prj: &Project) -> Vec<&ReportDef> {
    prj.resolved_items("report_definition", |s| s.report_definition)
}

fn label(items: &mut Vec<FormItem>, x: f32, y: f32, text: &'static str) {
    items.push(FormItem::label(p(x + 1.0, y + 1.8), tr(text), 1.6, 0.0));
}

fn value(items: &mut Vec<FormItem>, x: f32, y: f32, text: &str, size: f32, max_width: f32) {
    let mut t = FormItem::text(p(x + 2.0, y), text, size, Anchor::Left);
    if let FormItem::Text { max_width: m, .. } = &mut t {
        *m = max_width;
    }
    items.push(t);
}

fn line(items: &mut Vec<FormItem>, a: P, b: P, width: f32) {
    items.push(FormItem::line(a, b, width));
}

/// The built-in title blocks.
pub fn builtin() -> Vec<Form> {
    let (w, h) = (AREA_W, AREA_H);
    let ym = h / 2.0;
    let mut std = Vec::new();
    line(&mut std, p(0.0, 0.0), p(w, 0.0), 0.5);
    for x in [80.0, 140.0, 200.0, 320.0, 360.0] {
        line(&mut std, p(x, 0.0), p(x, h), 0.25);
    }
    for (x0, x1) in [(80.0, 140.0), (140.0, 200.0), (320.0, 360.0), (360.0, w)] {
        line(&mut std, p(x0, ym), p(x1, ym), 0.25);
    }
    label(&mut std, 0.0, 0.0, "Company");
    value(&mut std, 0.0, ym + 2.0, "{company}", 4.0, 76.0);
    label(&mut std, 80.0, 0.0, "Date");
    value(&mut std, 80.0, 9.0, "{date}", 2.5, 56.0);
    label(&mut std, 80.0, ym, "Creator");
    value(&mut std, 80.0, ym + 9.0, "{creator}", 2.5, 56.0);
    label(&mut std, 140.0, 0.0, "Revision");
    value(&mut std, 140.0, 9.0, "{revision}", 2.5, 56.0);
    label(&mut std, 140.0, ym, "Software");
    value(&mut std, 140.0, ym + 9.0, "{software}", 2.5, 56.0);
    label(&mut std, 200.0, 0.0, "Project / page description");
    value(&mut std, 200.0, 9.0, "{project}", 3.5, 116.0);
    value(&mut std, 200.0, 21.0, "{page.description}", 3.0, 116.0);
    label(&mut std, 320.0, 0.0, "Page");
    value(&mut std, 320.0, 9.5, "{page}", 4.0, 36.0);
    label(&mut std, 320.0, ym, "Type");
    value(&mut std, 320.0, ym + 9.0, "{page.type}", 2.5, 36.0);
    label(&mut std, 360.0, 0.0, "Sheet");
    value(&mut std, 360.0, 9.5, "{sheet} / {sheets}", 3.5, 36.0);
    label(&mut std, 360.0, ym, "Project");
    value(&mut std, 360.0, ym + 9.0, "{project}", 2.2, 36.0);

    let mut compact = Vec::new();
    line(&mut compact, p(0.0, 0.0), p(w, 0.0), 0.5);
    for x in [120.0, 300.0, 350.0] {
        line(&mut compact, p(x, 0.0), p(x, h), 0.25);
    }
    value(&mut compact, 0.0, 10.0, "{company}", 3.5, 115.0);
    value(&mut compact, 0.0, 22.0, "{project}", 3.0, 115.0);
    value(&mut compact, 120.0, 10.0, "{page.description}", 3.5, 175.0);
    value(&mut compact, 120.0, 22.0, "{page.structure}", 2.5, 175.0);
    label(&mut compact, 300.0, 0.0, "Revision / date");
    value(&mut compact, 300.0, 12.0, "{revision}", 3.0, 46.0);
    value(&mut compact, 300.0, 22.0, "{date}", 2.2, 46.0);
    label(&mut compact, 350.0, 0.0, "Page");
    value(&mut compact, 350.0, 12.0, "{page}", 4.0, 46.0);
    value(&mut compact, 350.0, 22.0, "{sheet} / {sheets}", 2.5, 46.0);

    vec![
        Form { name: STANDARD.into(), items: std },
        Form { name: COMPACT.into(), items: compact },
        Form { name: NONE.into(), items: Vec::new() },
    ]
}

/// Names of all title blocks of a project (its own first, those of its standards with them).
pub fn names(prj: &Project) -> Vec<String> {
    let mut v: Vec<String> = prj.resolved_items("title_block", |s| s.title_block).into_iter().map(|f| f.name.clone()).collect();
    for f in builtin() {
        if !v.contains(&f.name) {
            v.push(f.name);
        }
    }
    v
}

/// Makes the title block `name` the one of the pages that choose none (the standard one by its name).
pub fn set_default_title_block(prj: &mut Project, name: &str) -> Result<(), String> {
    if !names(prj).iter().any(|n| n == name) {
        return Err(tr_fmt!("No title block named {}", name));
    }
    prj.forms.default_title_block = if name == STANDARD { String::new() } else { name.into() };
    Ok(())
}

/// A title block by name as the list of standards finds it (the first standard that has it, or its
/// pin), before the built-in ones; unknown names give the standard title block.
pub fn find<'a>(prj: &'a Project, name: &str) -> Cow<'a, Form> {
    if let Some(f) = prj.library_title_block(name) {
        return Cow::Borrowed(f);
    }
    let mut all = builtin();
    let i = all.iter().position(|f| f.name == name).unwrap_or(0);
    Cow::Owned(all.swap_remove(i))
}

/// Name of the title block used on a page: its own, the one of its page type, the
/// one of its plot frame, the project default, the standard one.
pub fn title_block_name(prj: &Project, page_i: usize) -> String {
    let page = &prj.pages[page_i];
    let by_type = prj.forms.page_type_title_blocks.get(page_type(page.kind));
    if let Some(name) = [Some(&page.title_block), by_type].into_iter().flatten().find(|n| !n.is_empty()) {
        return name.clone();
    }
    let names = [crate::frame::of_page(prj, page_i).title_block, prj.forms.default_title_block.clone(), STANDARD.into()];
    names.into_iter().find(|n| !n.is_empty()).unwrap_or_default()
}

/// Title block used on a page.
pub fn title_block(prj: &Project, page_i: usize) -> Cow<'_, Form> {
    find(prj, &title_block_name(prj, page_i))
}

/// How far down the elements of a form reach (mm at scale 1): the lowest point of its
/// lines, rectangles, pictures and QR codes and the position of its texts.
pub fn height(form: &Form) -> f32 {
    form.items.iter().map(|it| match it {
        FormItem::Line { a, b, .. } | FormItem::Rect { a, b, .. } | FormItem::Image { a, b, .. } => a.y.max(b.y),
        FormItem::Text { pos, .. } => pos.y,
        FormItem::Qr { a, size, .. } => a.y + size,
        FormItem::Area { pts, .. } => pts.iter().map(|q| q.y).fold(0.0, f32::max),
    }).fold(0.0, f32::max)
}

fn structure_description(prj: &Project, aspect: crate::structure::Aspect, id: &str) -> String {
    prj.structures.entry(aspect, id).map(|e| extent::shown(prj, extent::IDENTIFIER_DESCRIPTION, None, &e.description)).unwrap_or_default()
}

fn structure_supplement(prj: &Project, aspect: crate::structure::Aspect, id: &str) -> String {
    prj.structures.entry(aspect, id).map(|e| extent::shown(prj, extent::IDENTIFIER_SUPPLEMENT, None, &e.supplement)).unwrap_or_default()
}

/// Value of one placeholder (without braces); `None` for unknown names.
pub fn placeholder(prj: &Project, page_i: usize, name: &str) -> Option<String> {
    let info = &prj.info;
    let page = &prj.pages[page_i];
    let rev = crate::revision::last_released(prj);
    let langs = &prj.languages;
    let v = match name {
        "project" => info.name.clone(),
        "project.description" => extent::shown(prj, extent::PROJECT_DESCRIPTION, None, &info.description),
        "project.description.line" => langs.one_line(&|l| extent::translate(prj, extent::PROJECT_DESCRIPTION, None, &info.description, l).lines().collect::<Vec<_>>().join(" ")),
        "company" => info.company.clone(),
        "creator" => info.creator.clone(),
        "date" => info.date.clone(),
        "revision" => info.revision.clone(),
        "software" => "OpenECraft".into(),
        "page" => prj.page_full_name(page),
        "page.name" => page.name.clone(),
        "page.description" => extent::shown(prj, extent::PAGE_DESCRIPTION, Some(page), &page.description),
        "page.structure" => crate::structure::page_structure(page),
        "page.function" => page.function.clone(),
        "page.location" => page.location.clone(),
        "page.installation" => page.installation.clone(),
        "page.product" => page.product.clone(),
        "page.function.description" => structure_description(prj, crate::structure::Aspect::Function, &page.function),
        "page.location.description" => structure_description(prj, crate::structure::Aspect::Location, &page.location),
        "page.function.supplement" => structure_supplement(prj, crate::structure::Aspect::Function, &page.function),
        "page.location.supplement" => structure_supplement(prj, crate::structure::Aspect::Location, &page.location),
        "page.designation" => prj.page_designation(page),
        "page.type" => match page.kind {
            PageKind::Schematic => tr("Schematic"),
            PageKind::Cover => tr("Cover"),
            PageKind::Report(_) => tr("Report"),
            PageKind::Mounting(_) => tr("Mounting"),
            PageKind::Drilling(_) => tr("Drilling pattern"),
            PageKind::Overview => tr("Overview"),
            PageKind::Graphic => tr("Graphics"),
            PageKind::Document => tr("Document"),
            PageKind::InstallationPlan(_) => tr("Installation plan"),
            PageKind::Model(_) => tr("Model view"),
        }
        .into(),
        "frame" => crate::frame::display_name(crate::frame::page_frame_name(prj, page_i)),
        "frame.paper" => crate::frame::of_page(prj, page_i).paper.name().into(),
        "frame.size" => crate::frame::of_page(prj, page_i).summary(),
        "frame.columns" => crate::frame::of_page(prj, page_i).column_count().to_string(),
        "frame.rows" => crate::frame::of_page(prj, page_i).row_count().to_string(),
        "frame.column.first" => crate::frame::column_range(prj, page_i).0,
        "frame.column.last" => crate::frame::column_range(prj, page_i).1,
        "sheet" => (page_i + 1).to_string(),
        "sheets" => prj.pages.len().to_string(),
        "page.previous" => page_i.checked_sub(1).map(|i| prj.page_full_name(&prj.pages[i])).unwrap_or_default(),
        "page.next" => prj.pages.get(page_i + 1).map(|pg| prj.page_full_name(pg)).unwrap_or_default(),
        "rev.name" => rev.map(|r| r.name.clone()).unwrap_or_default(),
        "rev.date" => rev.map(|r| r.date.clone()).unwrap_or_default(),
        "rev.author" => rev.map(|r| r.author.clone()).unwrap_or_default(),
        "rev.description" => rev.map(|r| extent::shown(prj, extent::REVISION_DESCRIPTION, None, &r.description)).unwrap_or_default(),
        "rev.status" => revision_status(prj),
        "rev.approved_by" | "rev.approved_date" => revision_placeholder(prj, &format!("1.{}", &name[4..]))?,
        _ => match name.strip_prefix("prop:") {
            Some(key) => prop_placeholder(prj, page, key),
            None => match name.strip_prefix("page.").map(|k| k.split_once('.').unwrap_or((k, ""))).and_then(|(k, rest)| Some((crate::structure::page_aspect(k).filter(|p| p.key == k)?, rest))) {
                Some((kind, "")) => kind.of(page).to_string(),
                Some((kind, "description")) => extent::shown(prj, extent::IDENTIFIER_DESCRIPTION, None, prj.structures.code_description(kind.key, kind.of(page))),
                Some((kind, "supplement")) => prj.structures.code(kind.key, kind.of(page)).map(|c| extent::shown(prj, extent::IDENTIFIER_SUPPLEMENT, None, &c.supplement)).unwrap_or_default(),
                Some(_) => return None,
                None => revision_placeholder(prj, name.strip_prefix("rev.")?)?,
            },
        },
    };
    Some(v)
}

/// `{rev.N.field}`: a field of the N-th last released revision (1: the last one),
/// for revision tables in title blocks; empty when there are fewer revisions.
fn revision_placeholder(prj: &Project, name: &str) -> Option<String> {
    let (n, field) = name.split_once('.')?;
    let n: usize = n.parse().ok().filter(|n| *n > 0)?;
    let released = |r: &&crate::revision::Revision| r.state == crate::revision::State::Released;
    let i = prj.revisions.iter().enumerate().rev().filter(|(_, r)| released(r)).nth(n - 1).map(|(i, _)| i);
    let rev = i.map(|i| &prj.revisions[i]);
    let v = |f: fn(&crate::revision::Revision) -> &String| rev.map(|r| f(r).clone()).unwrap_or_default();
    Some(match field {
        "name" => v(|r| &r.name),
        "date" => v(|r| &r.date),
        "author" => v(|r| &r.author),
        "description" => extent::shown(prj, extent::REVISION_DESCRIPTION, None, &v(|r| &r.description)),
        "approved_by" => i.map(|i| approvals(prj, i).0).unwrap_or_default(),
        "approved_date" => i.map(|i| approvals(prj, i).1).unwrap_or_default(),
        _ => return None,
    })
}

/// Who approved revision `i` in its last review round (approvers of the project
/// workflow, in the order they decided) and the date of the last approval.
pub fn approvals(prj: &Project, i: usize) -> (String, String) {
    let ok: Vec<_> = crate::revision::decisions(prj, i).into_iter().filter(|a| a.approved).collect();
    let users: Vec<&str> = ok.iter().map(|a| a.user.as_str()).collect();
    let date = ok.iter().map(|a| a.date.as_str()).max().unwrap_or("");
    (users.join(", "), date.to_string())
}

/// State of the project in the revision workflow: the status of the revision being
/// prepared, otherwise "released" (or "draft" before the first release).
fn revision_status(prj: &Project) -> String {
    let status = match crate::revision::open_revision(prj) {
        Some(i) => Some(i),
        None => crate::revision::last_released_index(prj),
    };
    status.map_or_else(|| crate::revision::Status::Draft.title().into(), |i| crate::revision::status_text(prj, i))
}

/// Text of the stamp across the pages in the current state of the revision
/// workflow (placeholders not filled yet); `None` when there is none.
pub fn stamp_text(prj: &Project) -> Option<&str> {
    use crate::revision::Status;
    let s = &prj.forms.stamp;
    let text = match crate::revision::open_revision(prj).map(|i| crate::revision::status(prj, i)) {
        Some(Status::Draft) => &s.draft,
        Some(Status::InReview | Status::Rejected) => &s.review,
        Some(Status::Approved) => &s.approved,
        Some(Status::Released | Status::Checkpoint) => &s.released,
        None if crate::revision::last_released(prj).is_some() => &s.released,
        None => &s.draft,
    };
    Some(text.as_str()).filter(|t| !t.trim().is_empty())
}

/// Draws the stamp across the drawing area of a page (below its content).
pub fn draw_stamp(d: &mut dyn Draw, prj: &Project, page_i: usize) {
    let Some(text) = stamp_text(prj) else { return };
    let text = fill(text, prj, page_i);
    let s = &prj.forms.stamp;
    let area = crate::frame::of_page(prj, page_i).area();
    let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f32;
    let lines = text.lines().count().max(1) as f32;
    // Fitted: the longest line along 70 % of the page's diagonal at the angle.
    let (sin, cos) = s.angle.to_radians().sin_cos();
    let reach = (area.width() / cos.abs().max(0.01)).min(area.height() / sin.abs().max(0.01)) * 0.7;
    let size = if s.size > 0.0 { s.size } else { (reach / (longest * crate::text::LETTER)).clamp(5.0, 80.0) };
    let style = crate::render::TextStyle { angle: s.angle, bold: true, ..crate::render::TextStyle::plain(size, Anchor::Center, VAnchor::Middle) };
    let c = area.center();
    for (i, l) in text.lines().enumerate() {
        // Lines below each other across the text's direction.
        let off = (i as f32 - (lines - 1.0) / 2.0) * size * 1.3;
        d.styled_text(c + p(off * sin, off * cos), l, &style, Ink::Color(s.color));
    }
}

/// `{prop:key}`: a project or page property of the database (shown with its unit),
/// otherwise a free project property by name.
fn prop_placeholder(prj: &Project, page: &crate::model::Page, key: &str) -> String {
    use crate::properties::{self, Object, ObjectClass};
    use crate::schema::{applies, Schema};
    // A free project property of that name wins over a short name of the registry.
    let by_short = |class| if prj.info.properties.contains_key(key) { None } else { Schema::of(prj).by_short_name(class, key).ok().flatten() };
    let def = properties::valid_key(prj, key).or_else(|| by_short(ObjectClass::Project)).or_else(|| by_short(ObjectClass::Page));
    let shown = |d: &properties::PropDef, object: &Object| {
        crate::props::in_languages(prj, object, &d.key, properties::display(prj, object, &d.key))
    };
    match def {
        Some(d) if applies(d, ObjectClass::Project) => shown(d, &Object::Project),
        Some(d) if applies(d, ObjectClass::Page) => shown(d, &Object::Page(page.id)),
        _ => prj.info.properties.get(key).cloned().unwrap_or_default(),
    }
}

/// Replaces the placeholders of a text; unknown ones stay as they are.
pub fn fill(text: &str, prj: &Project, page_i: usize) -> String {
    fill_with(text, prj, page_i, &|_| None)
}

/// [`fill`] with further placeholders: `extra` is asked first.
fn fill_with(text: &str, prj: &Project, page_i: usize, extra: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        if rest.starts_with("{{") || rest.starts_with("}}") {
            out.push_str(&rest[..1]);
            i += 2;
            continue;
        }
        if let (true, Some(end)) = (rest.starts_with('{'), rest.find('}')) {
            let name = rest[1..end].trim();
            match extra(name).or_else(|| placeholder(prj, page_i, name)) {
                Some(v) => out.push_str(&v),
                None => out.push_str(&rest[..=end]),
            }
            i += end + 1;
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// The names of the placeholders of a text that [`fill`] looks up, in their order.
pub fn placeholder_names(text: &str) -> Vec<&str> {
    let (mut out, mut rest) = (Vec::new(), text);
    while let Some(at) = rest.find(['{', '}']) {
        rest = &rest[at..];
        rest = match (rest.starts_with("{{") || rest.starts_with("}}"), rest.starts_with('{').then(|| rest.find('}')).flatten()) {
            (true, _) => &rest[2..],
            (false, Some(end)) => {
                out.push(rest[1..end].trim());
                &rest[end + 1..]
            }
            (false, None) => &rest[1..],
        };
    }
    out
}

/// A text of the drawing of a frame `f` at `pos`: `{frame.column}` and `{frame.row}` give the
/// column and row there (the columns of the page start after `offset` others; empty on
/// pages without strips), the other placeholders are filled as in title blocks.
pub fn fill_frame_text(text: &str, prj: &Project, page_i: usize, f: &crate::frame::PlotFrame, offset: usize, pos: P) -> String {
    let strips = crate::frame::has_strips(prj.pages[page_i].kind);
    fill_with(text, prj, page_i, &|name| match name {
        "frame.column" => Some(if strips { f.column_label(f.column_index(pos), offset) } else { String::new() }),
        "frame.row" => Some(if strips { f.row_of(pos) } else { String::new() }),
        _ => None,
    })
}

/// Width of a text as the exports draw it ([`crate::text::drawn_width`]).
pub fn text_width(text: &str, size: f32, bold: bool) -> f32 {
    crate::text::drawn_width(text, size, bold)
}

/// Draws a title block for a page into the title block area of its plot frame.
pub fn draw(d: &mut dyn Draw, form: &Form, prj: &Project, page_i: usize) {
    let frame = crate::frame::of_page(prj, page_i);
    draw_at(d, form, prj, page_i, frame.title_origin(), frame.title_scale());
}

/// Draws a title block with its top left corner at `o`, scaled by `k`.
pub fn draw_at(d: &mut dyn Draw, form: &Form, prj: &Project, page_i: usize, o: P, k: f32) {
    let page_type = Some(page_type(prj.pages[page_i].kind));
    let value = |text: &str| fill(text, prj, page_i);
    let items = in_languages(&form.items, prj, &value);
    draw_items(d, &items, o, k, &Context { logo: prj.info.logo.as_ref(), page_type, value: &|text| prj.languages.first(&|_| value(text)) });
}

/// The texts of a form a field of the project fills (`value`) in the display languages. They keep to the place of the one
/// line there was: smaller and one below the other around it, or on one line, which shrinks to the width of its field.
fn in_languages<'a>(items: &'a [FormItem], prj: &Project, value: &dyn Fn(&str) -> String) -> Cow<'a, [FormItem]> {
    let langs = &prj.languages;
    if langs.display.len() < 2 {
        return Cow::Borrowed(items);
    }
    let mut out = items.to_vec();
    for item in &mut out {
        let FormItem::Text { pos, text, size, angle, .. } = item else { continue };
        if !text.contains('{') {
            continue;
        }
        let versions = langs.versions(&crate::model::PropLanguages::Source, &|_| value(text));
        if versions.len() < 2 {
            continue;
        }
        let shown = if langs.separator.is_empty() {
            let count = |t: &str| t.lines().count().max(1) as f32;
            let small = (*size * 1.25 / versions.len() as f32).max(1.0).min(*size);
            let shown = versions.join("\n");
            // The middle of the lines stays where it was.
            let down = ((count(&versions[0]) - 1.0) * *size - (count(&shown) - 1.0) * small) * 0.7;
            let (sin, cos) = angle.to_radians().sin_cos();
            *pos = *pos + p(down * sin, down * cos);
            *size = small;
            shown
        } else {
            langs.one_line(&|_| value(text))
        };
        *text = shown.replace('{', "{{").replace('}', "}}");
    }
    Cow::Owned(out)
}

/// What the elements of a form are drawn with.
pub struct Context<'a> {
    /// Drawn by images without a picture.
    pub logo: Option<&'a Picture>,
    /// Type of the page (`PAGE_TYPES`) for the conditions of the elements; `None`
    /// draws every element (editor).
    pub page_type: Option<&'a str>,
    /// Fills the placeholders of texts, QR codes and conditions.
    pub value: &'a dyn Fn(&str) -> String,
}

/// Whether an element is drawn in a context.
pub fn shown(show: &Show, ctx: &Context) -> bool {
    let Some(page_type) = ctx.page_type else { return true };
    (show.page_types.is_empty() || show.page_types.iter().any(|t| t == page_type)) && (show.filled.trim().is_empty() || !(ctx.value)(&show.filled).trim().is_empty())
}

/// Draws a QR code of `text` as runs of dark modules, `size` mm wide, top left at `a`.
pub fn draw_qr(d: &mut dyn Draw, a: P, size: f32, text: &str, ink: Ink) {
    let Some(qr) = crate::qr::Qr::encode(text) else { return };
    let m = size / qr.size as f32;
    for y in 0..qr.size {
        let mut x = 0;
        while x < qr.size {
            if !qr.dark(x, y) {
                x += 1;
                continue;
            }
            let start = x;
            while qr.dark(x, y) {
                x += 1;
            }
            d.rect(a + p(start as f32 * m, y as f32 * m), a + p(x as f32 * m, (y + 1) as f32 * m), 0.0, ink, true);
        }
    }
}

/// The pictures drawn on a page by its title block, its drawn report form and the
/// cover page, for loading them as textures.
pub fn page_pictures(prj: &Project, page_i: usize) -> Vec<Picture> {
    let logo = prj.info.logo.as_ref();
    let page = &prj.pages[page_i];
    let mut items: Vec<FormItem> = title_block(prj, page_i).items.clone();
    if let PageKind::Report(kind) = page.kind {
        let scheme = page.report.as_ref().map(|r| r.scheme.as_str()).unwrap_or("");
        if let Some(l) = report_form(prj, kind, scheme).and_then(|f| f.layout.as_ref()) {
            items.extend(l.header.iter().chain(&l.row).cloned());
        }
    }
    let from_items = items.iter().filter_map(|it| match it {
        FormItem::Image { picture, .. } => picture.as_ref().or(logo),
        _ => None,
    });
    let cover = logo.filter(|_| page.kind == PageKind::Cover);
    let mut out: Vec<Picture> = Vec::new();
    for pic in from_items.chain(cover) {
        if !out.contains(pic) {
            out.push(pic.clone());
        }
    }
    out
}

/// Draws form items with their origin at `o`, scaled by `k`.
pub fn draw_items(d: &mut dyn Draw, items: &[FormItem], o: P, k: f32, ctx: &Context) {
    let at = |q: P| o + q * k;
    let value = ctx.value;
    for item in items.iter().filter(|it| shown(it.show(), ctx)) {
        match item {
            FormItem::Line { a, b, width, color, dashed, .. } => d.line(at(*a), at(*b), width * k, color.map(Ink::Color).unwrap_or(Ink::Frame), *dashed),
            FormItem::Rect { a, b, width, fill, color, dashed, .. } => {
                let ink = color.map(Ink::Color).unwrap_or(Ink::Frame);
                if *fill {
                    d.rect(at(*a), at(*b), 0.0, color.map(Ink::Color).unwrap_or(Ink::Plate), true);
                }
                if *width > 0.0 && *dashed {
                    let (a, b) = (at(*a), at(*b));
                    let c = [a, p(b.x, a.y), b, p(a.x, b.y), a];
                    for s in c.windows(2) {
                        d.line(s[0], s[1], width * k, ink, true);
                    }
                } else if *width > 0.0 {
                    d.rect(at(*a), at(*b), width * k, ink, false);
                }
            }
            FormItem::Area { pts, holes, color, .. } => {
                let ring = |ring: &[P]| ring.iter().map(|q| at(*q)).collect::<Vec<P>>();
                let holes: Vec<Vec<P>> = holes.iter().map(|h| ring(h)).collect();
                d.area(&ring(pts), &holes, color.map(Ink::Color).unwrap_or(Ink::Frame));
            }
            FormItem::Text { pos, text, size, anchor, label, max_width, width_factor, bold, italic, angle, color, .. } => {
                let ink = color.map(Ink::Color).unwrap_or(if *label { Ink::FrameText } else { Ink::Text });
                let value = value(text);
                let wf = crate::model::width_factor(*width_factor);
                // Further lines follow below the first one in the text's direction.
                let (sin, cos) = angle.to_radians().sin_cos();
                for (i, l) in value.lines().enumerate() {
                    let w = text_width(l, *size, *bold) * wf;
                    let size = if *max_width > 0.0 && w > *max_width { (size * max_width / w).max(1.0) } else { *size };
                    let dy = i as f32 * size * 1.4;
                    let pos = at(*pos + p(dy * sin, dy * cos));
                    if *bold || *italic || *angle != 0.0 || wf != 1.0 {
                        let plain = crate::render::TextStyle::plain(size * k, *anchor, VAnchor::Middle);
                        let style = crate::render::TextStyle { angle: *angle, bold: *bold, italic: *italic, width: wf, ..plain };
                        d.styled_text(pos, l, &style, ink);
                    } else {
                        d.text(pos, l, size * k, *anchor, VAnchor::Middle, ink);
                    }
                }
            }
            FormItem::Image { a, b, picture, .. } => {
                if let Some(pic) = picture.as_ref().or(ctx.logo) {
                    d.image(&fitted_image(pic, at(*a), at(*b)));
                }
            }
            FormItem::Qr { a, size, text, .. } => {
                let text = value(text);
                if !text.trim().is_empty() {
                    draw_qr(d, at(*a), size * k, &text, Ink::Text);
                }
            }
        }
    }
}

/// Replaces the column placeholders of a text with the cells of a report row; a
/// placeholder names a column by its key (`keys`, English) or its title (`headers`).
/// Other placeholders stay as they are.
pub fn fill_row(text: &str, keys: &[String], headers: &[String], row: &[String]) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        if let Some(escaped) = after.strip_prefix("{{") {
            out.push_str("{{");
            rest = escaped;
            continue;
        }
        let Some(end) = after.find('}') else {
            out.push_str(after);
            return out;
        };
        let name = after[1..end].trim();
        let col = keys.iter().position(|k| k == name).or_else(|| headers.iter().position(|h| h == name)).or_else(|| keys.iter().position(|k| crate::table::other_unit(k).is_some_and(|o| header_matches(&Text::Borrowed(o), name))));
        match col {
            Some(i) => out.push_str(&row.get(i).map(|c| c.replace('{', "{{").replace('}', "}}")).unwrap_or_default()),
            None => out.push_str(&after[..=end]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Draws a report page with the user's form: the header once, the row drawing for
/// every row (`o`: top left corner of the drawing area). Rows link to where their
/// entry is in the schematic.
pub fn draw_layout(d: &mut dyn Draw, layout: &FormLayout, t: &crate::model::report_blocks::PageTable, prj: &Project, page_i: usize, o: P) {
    let page_value = |text: &str| fill(&text.replace("{report}", &t.title.replace('{', "{{").replace('}', "}}")), prj, page_i);
    let (logo, page_type) = (prj.info.logo.as_ref(), Some(page_type(prj.pages[page_i].kind)));
    let first = |text: &str| prj.languages.first(&|_| page_value(text));
    draw_items(d, &in_languages(&layout.header, prj, &page_value), o, 1.0, &Context { logo, page_type, value: &first });
    let bounds = items_bounds(&layout.row);
    for (ri, row) in t.rows.iter().enumerate() {
        let at = o + layout.first_row + layout.step * ri as f32;
        draw_items(d, &layout.row, at, 1.0, &Context { logo, page_type, value: &|text| prj.languages.one_line(&|_| page_value(&fill_row(text, &t.keys, &t.headers, row))) });
        if let (Some(Some((page, _))), Some((a, b))) = (t.targets.get(ri), bounds) {
            d.link(at + a, at + b, *page);
        }
    }
}

/// Smallest rectangle around form items (texts by their estimated width).
pub fn items_bounds(items: &[FormItem]) -> Option<(P, P)> {
    let mut pts = Vec::new();
    for it in items {
        match it {
            FormItem::Line { a, b, .. } | FormItem::Rect { a, b, .. } | FormItem::Image { a, b, .. } => pts.extend([*a, *b]),
            FormItem::Qr { a, size, .. } => pts.extend([*a, *a + p(*size, *size)]),
            FormItem::Area { pts: outline, .. } => pts.extend(outline),
            FormItem::Text { pos, text, size, anchor, width_factor, bold, .. } => {
                let w = text_width(text, *size, *bold) * crate::model::width_factor(*width_factor);
                let x = match anchor {
                    Anchor::Left => pos.x,
                    Anchor::Center => pos.x - w / 2.0,
                    Anchor::Right => pos.x - w,
                };
                pts.extend([p(x, pos.y - size / 2.0), p(x + w, pos.y + size / 2.0)]);
            }
        }
    }
    let first = *pts.first()?;
    Some(pts.iter().fold((first, first), |(lo, hi), q| (p(lo.x.min(q.x), lo.y.min(q.y)), p(hi.x.max(q.x), hi.y.max(q.y)))))
}

/// A form to start from: the report's columns (`keys` with their `titles`) as a
/// table of `width` mm, a heading with the report name, column titles and one line
/// per row.
pub fn starting_layout(keys: &[&str], titles: &[&str], widths: &[f32], width: f32) -> FormLayout {
    let total: f32 = widths.iter().sum::<f32>().max(0.01);
    let mut xs = vec![0.0];
    for w in widths {
        xs.push(xs.last().unwrap_or(&0.0) + w / total * width);
    }
    let (top, row_h) = (19.0, 6.0);
    let mut header = vec![
        FormItem::text(p(0.0, 9.0), "{report}", 6.0, Anchor::Left),
        FormItem::rect(p(0.0, top), p(width, top + row_h), 0.35, false),
    ];
    let mut row = vec![FormItem::line(p(0.0, row_h), p(width, row_h), 0.1)];
    for (i, key) in keys.iter().enumerate() {
        let (x, w) = (xs[i], xs[i + 1] - xs[i]);
        let title = titles.get(i).copied().unwrap_or(key);
        header.push(FormItem::label(p(x + 1.2, top + row_h / 2.0), title, 2.4, w - 2.0));
        let mut cell = FormItem::text(p(x + 1.2, row_h / 2.0), &format!("{{{key}}}"), 2.2, Anchor::Left);
        if let FormItem::Text { max_width, .. } = &mut cell {
            *max_width = w - 2.0;
        }
        row.push(cell);
        if i > 0 {
            row.push(FormItem::line(p(x, 0.0), p(x, row_h), 0.15));
        }
    }
    row.push(FormItem::line(p(0.0, 0.0), p(0.0, row_h), 0.3));
    row.push(FormItem::line(p(width, 0.0), p(width, row_h), 0.3));
    FormLayout { header, row, first_row: p(0.0, top + row_h), step: p(0.0, row_h) }
}

/// The part data the bill of materials can show besides its own columns, when a form names
/// it: the built-in part properties (identifier, order number, supplier, weight …) but those
/// its own columns show already (part and type number, manufacturer, description, unit, price).
pub fn part_columns() -> impl Iterator<Item = &'static crate::properties::PropDef> {
    const OWN: [&str; 8] = ["part.number", "part.type_number", "part.manufacturer", "part.description", "part.quantity_unit", "part.price", "part.price_unit", "part.currency"];
    crate::properties::builtin().iter().filter(|d| d.class == crate::properties::ObjectClass::Part && !OWN.contains(&d.key.as_str()))
}

/// The part data of [`part_columns`] a column name of a form means: the key of the property
/// (`part.identifier`), the key without `part.` (`identifier`, `order_number`) or its name in
/// any language (`Identifying letter`).
pub fn part_column(name: &str) -> Option<&'static crate::properties::PropDef> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let short = name.strip_prefix("part.").unwrap_or(name);
    part_columns().find(|d| d.key.strip_prefix("part.").is_some_and(|k| k.eq_ignore_ascii_case(short))).or_else(|| part_columns().find(|d| header_matches(&Text::Borrowed(d.name.as_str()), name)))
}

/// The columns a form can add to the report `kind` besides those of its `table`: the part
/// data of the bill of materials ([`part_columns`]) it does not show yet.
pub fn offered_columns(kind: ReportId, table: &Table) -> Vec<&'static crate::properties::PropDef> {
    if kind != ReportId::from(crate::model::ReportKind::BillOfMaterials) {
        return Vec::new();
    }
    part_columns().filter(|d| !table.headers.iter().any(|h| header_matches(h, &d.name))).collect()
}

/// Index of the column a form names: by its header (key or any translation), else the part
/// data the name means by the name of its property ([`part_column`]).
pub fn find_column(headers: &[Text], name: &str) -> Option<usize> {
    headers.iter().position(|h| header_matches(h, name)).or_else(|| {
        let d = part_column(name)?;
        headers.iter().position(|h| header_matches(h, &d.name))
    })
}

/// The names a form gives columns by: shown, filtered, sorted, grouped, summed, sized, aligned and starting pages.
pub fn named_columns(form: &ReportForm) -> Vec<&str> {
    let mut out: Vec<&str> = form.columns.iter().map(String::as_str).collect();
    out.extend(form.filters.iter().map(|f| f.column.as_str()));
    out.extend(form.sort.iter().map(|k| k.column.as_str()));
    out.extend(std::iter::once(form.group.as_str()).filter(|g| !g.is_empty()));
    out.extend(form.totals.iter().map(String::as_str));
    out.extend(form.headings.iter().map(String::as_str));
    out.extend(form.widths.keys().map(String::as_str));
    out.extend(form.align.keys().map(String::as_str));
    out.extend(form.new_page.iter().map(String::as_str));
    let mut seen = std::collections::BTreeSet::new();
    out.retain(|n| seen.insert(*n));
    out
}

/// The names of a form that are no column of the report `table` (a misspelt column, or part
/// data that does not exist), in the order of [`named_columns`].
pub fn unknown_columns<'a>(form: &'a ReportForm, table: &Table) -> Vec<&'a str> {
    named_columns(form).into_iter().filter(|n| find_column(&table.headers, n).is_none()).collect()
}

/// Indices of the report columns shown by a form (if it chooses none or none of its columns
/// exist: all but those the report has only on demand, [`Table::on_demand`]).
pub fn report_columns(form: Option<&ReportForm>, table: &Table) -> Vec<usize> {
    let chosen: Vec<usize> = form.map(|f| f.columns.iter().filter_map(|c| find_column(&table.headers, c)).collect()).unwrap_or_default();
    if chosen.is_empty() {
        (0..table.headers.len()).filter(|c| !table.on_demand.contains(c)).collect()
    } else {
        chosen
    }
}

/// The column list a form stores for the columns `shown` in this order: none when they are the
/// ones it shows without a list, in the order of the report.
pub fn column_list(table: &Table, shown: &[usize]) -> Vec<String> {
    let standard: Vec<usize> = (0..table.headers.len()).filter(|c| !table.on_demand.contains(c)).collect();
    if shown == standard.as_slice() {
        Vec::new()
    } else {
        shown.iter().map(|&c| table.headers[c].to_string()).collect()
    }
}

/// Moves the shown report column `column` before the shown column `before` (`None`: to the
/// end of the shown ones); hidden columns stay hidden, as their order is not stored. The
/// form keeps no list when all columns are shown in the order of the headers.
pub fn move_report_column(form: &mut ReportForm, table: &Table, column: &str, before: Option<&str>) -> Result<(), String> {
    let mut shown = report_columns(Some(form), table);
    let at = |v: &[usize], name: &str| {
        let c = find_column(&table.headers, name).ok_or_else(|| tr_fmt!("{} is not a column of the report", name))?;
        v.iter().position(|&x| x == c).ok_or_else(|| tr_fmt!("{} is not a column of the report", name))
    };
    if crate::model::move_before_by(&mut shown, column, before, at)? {
        form.columns = column_list(table, &shown);
    }
    Ok(())
}

/// The value a form stores for a header (by key or any of its translations, or by the
/// name of the part data of the column).
pub fn header_value<'a, T>(map: &'a BTreeMap<String, T>, header: &Text) -> Option<&'a T> {
    let part_data = || part_columns().any(|d| **header == *d.name);
    map.iter().find(|(k, _)| header_matches(header, k)).or_else(|| map.iter().find(|(k, _)| part_data() && part_column(k).is_some_and(|d| header_matches(header, &d.name)))).map(|(_, v)| v)
}

/// Behaviour of [`FormItem`] that needs more than the model.
pub trait FormItemExt {
    /// Distance from `q` (title block coordinates) for picking in the editor.
    fn distance(&self, q: P) -> f32;
}

impl FormItemExt for FormItem {
    fn distance(&self, q: P) -> f32 {
        match self {
            FormItem::Line { a, b, .. } => crate::geom::dist_to_segment(q, *a, *b),
            FormItem::Rect { a, b, .. } => {
                let c = [*a, p(b.x, a.y), *b, p(a.x, b.y), *a];
                c.windows(2).map(|s| crate::geom::dist_to_segment(q, s[0], s[1])).fold(f32::INFINITY, f32::min)
            }
            FormItem::Area { pts, holes, .. } => {
                use crate::model::region::contains;
                let to = |ring: &[P]| (0..ring.len()).map(|i| crate::geom::dist_to_segment(q, ring[i], ring[(i + 1) % ring.len()])).fold(f32::INFINITY, f32::min);
                let near = holes.iter().map(|h| to(h)).fold(to(pts), f32::min);
                // What is drawn on the area comes first.
                if contains(pts, q) && !holes.iter().any(|h| contains(h, q)) { near.min(0.1) } else { near }
            }
            FormItem::Image { .. } | FormItem::Qr { .. } => {
                let (lo, hi) = self.area().unwrap_or_default();
                let dx = (lo.x - q.x).max(q.x - hi.x).max(0.0);
                let dy = (lo.y - q.y).max(q.y - hi.y).max(0.0);
                (dx * dx + dy * dy).sqrt()
            }
            FormItem::Text { pos, text, size, anchor, width_factor, bold, .. } => {
                let w = text_width(text, *size, *bold) * crate::model::width_factor(*width_factor);
                let x0 = match anchor {
                    Anchor::Left => pos.x,
                    Anchor::Center => pos.x - w / 2.0,
                    Anchor::Right => pos.x - w,
                };
                let dx = (x0 - q.x).max(q.x - (x0 + w)).max(0.0);
                let dy = ((q.y - pos.y).abs() - size * 0.6).max(0.0);
                (dx * dx + dy * dy).sqrt()
            }
        }
    }
}

#[cfg(test)]
mod tests;
