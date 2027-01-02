//! What the forms of a project name and nothing fills in (roadmap F14.9): placeholders of title blocks, plot frames, the
//! stamp and drawn report forms, columns of report forms and schemes, and the report schemes devices and cables choose.

use crate::reports::PART_COLUMNS;
use openecraft_core::forms;
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::forms::{FormItem, ReportForm};
use openecraft_core::model::*;
use openecraft_core::params::Text;
use openecraft_core::symbols::Prim;
use openecraft_core::table::header_matches;
use openecraft_i18n::{tr, tr_const};
use std::collections::{BTreeMap, BTreeSet};

/// What the check reads: a project with the forms and what decides about their columns and placeholders, on one empty
/// page, and the report schemes devices and cables have of their own by tag.
#[derive(PartialEq)]
pub(super) struct Contents {
    prj: Project,
    own: Vec<(String, String)>,
}

pub(super) fn contents(prj: &Project) -> Contents {
    let mut bare = Project::new_default();
    (bare.forms, bare.standards) = (prj.forms.clone(), prj.standards.clone());
    (bare.property_db, bare.structures) = (prj.property_db.clone(), prj.structures.clone());
    let devices = prj.names.keys().map(|t| t.to_string()).filter(|t| prj.device_own(t, "device.report_scheme").is_some());
    let cables = prj.cables.iter().filter(|c| c.own(prj, "cable.report_scheme").is_some()).map(|c| c.tag.to_string());
    let tags: BTreeSet<String> = devices.chain(cables).collect();
    let own = tags.into_iter().map(|t| (forms::own_scheme(prj, &t), t)).filter(|(s, _)| !s.trim().is_empty()).map(|(s, t)| (t, s)).collect();
    Contents { prj: bare, own }
}

/// The columns a report can have in a project: those it has without any data and those it adds with some. `None`: not
/// known, as for a report of a plugin.
fn possible_columns(prj: &Project, an: &openecraft_core::analysis::Analysis, id: ReportId) -> Option<Vec<Text>> {
    if prj.library_report_definition(id.as_str()).is_some_and(|d| d.unknown().is_some()) {
        return None;
    }
    let table = an.report(prj, id)?;
    let mut out = table.headers.clone();
    if out.is_empty() {
        return None;
    }
    let part = || PART_COLUMNS.iter().map(|c| Text::Borrowed(c.0));
    match id.builtin() {
        Some(ReportKind::DeviceList) => {
            out.extend(part());
            out.extend([tr_const!("Type designation (%)"), tr_const!("Further reference designations")].map(Text::Borrowed));
        }
        Some(ReportKind::PanelLegend) => out.extend(part()),
        // A column per level of the pages in use.
        Some(ReportKind::TableOfContents) => out.extend(openecraft_core::page_tree::Level::all().into_iter().map(|l| Text::Borrowed(l.title_key()))),
        _ => {}
    }
    Some(out)
}

/// The texts of form items with placeholders, those of the condition an item is drawn under too.
fn texts<'a>(items: impl IntoIterator<Item = &'a FormItem>) -> impl Iterator<Item = &'a str> {
    items.into_iter().flat_map(|i| {
        let text = match i {
            FormItem::Text { text, .. } | FormItem::Qr { text, .. } => text.as_str(),
            _ => "",
        };
        [text, i.show().filled.as_str()]
    })
}

/// The placeholders of `texts` nothing fills in, each once.
fn unfilled<'a>(texts: impl IntoIterator<Item = &'a str>, known: impl Fn(&str) -> bool) -> Vec<&'a str> {
    let mut out = Vec::new();
    for name in texts.into_iter().flat_map(forms::placeholder_names) {
        if !known(name) && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

pub(super) fn problems(c: &Contents) -> Vec<Issue> {
    let prj = &c.prj;
    let mut v = Vec::new();
    let page = |name: &str| forms::placeholder(prj, 0, name).is_some();
    let braced = |name: &str| format!("{{{name}}}");
    for f in prj.resolved_items("title_block", |s| s.title_block) {
        for name in unfilled(texts(&f.items), page) {
            v.push(openecraft_core::issue!(Severity::Warning, None, "Title block {}: nothing fills in the placeholder {}", f.name, braced(name)));
        }
    }
    for f in prj.resolved_items("plot_frame", |s| s.plot_frame) {
        let art = f.artwork.iter().filter_map(|p| if let Prim::Text { text, .. } = p { Some(text.as_str()) } else { None });
        for name in unfilled(art, |n| matches!(n, "frame.column" | "frame.row") || page(n)) {
            v.push(openecraft_core::issue!(Severity::Warning, None, "Plot frame {}: nothing fills in the placeholder {}", f.name, braced(name)));
        }
    }
    let stamp = &prj.forms.stamp;
    for name in unfilled([&stamp.draft, &stamp.review, &stamp.approved, &stamp.released].map(String::as_str), page) {
        v.push(openecraft_core::issue!(Severity::Warning, None, "Stamp: nothing fills in the placeholder {}", braced(name)));
    }
    report_forms(prj, &mut v);
    let schemes: BTreeSet<&str> = forms::schemes(prj).into_iter().map(|s| s.name.as_str()).collect();
    for (tag, scheme) in c.own.iter().filter(|(_, s)| !schemes.contains(s.as_str())) {
        v.push(openecraft_core::issue!(Severity::Warning, None, "{}: no report has a scheme {}, so its pages take that of the report block", tag, scheme).discriminated(tag.clone()));
    }
    v
}

/// The columns and placeholders of the report forms and schemes that no column of their report has.
fn report_forms(prj: &Project, v: &mut Vec<Issue>) {
    let an = crate::builtin_analysis(prj);
    let own = an.reports().iter().map(|r| ReportId::new(&r.name)).filter_map(|id| Some((id, "", prj.library_report_form(id)?)));
    let named: Vec<(ReportId, &str, &ReportForm)> = own.chain(forms::schemes(prj).into_iter().map(|s| (s.kind, s.name.as_str(), &s.form))).collect();
    let mut columns: BTreeMap<ReportId, Option<Vec<Text>>> = BTreeMap::new();
    for (id, scheme, form) in named {
        let title = an.reports().iter().find(|r| r.name == id.as_str()).map_or(id.as_str(), |r| match &r.title {
            Text::Borrowed(key) => tr(key),
            Text::Owned(title) => title,
        });
        let Some(headers) = columns.entry(id).or_insert_with(|| possible_columns(prj, &an, id)).as_deref() else { continue };
        let column = |name: &str| forms::find_column(headers, name).is_some() || (id == ReportKind::BillOfMaterials.into() && forms::part_column(name).is_some());
        for name in forms::named_columns(form).into_iter().filter(|n| !column(n)) {
            v.push(match scheme {
                "" => openecraft_core::issue!(Severity::Warning, None, "Form of the report {}: the report has no column {}", title, name),
                _ => openecraft_core::issue!(Severity::Warning, None, "Scheme {} of the report {}: the report has no column {}", scheme, title, name),
            });
        }
        let Some(layout) = &form.layout else { continue };
        let page = |n: &str| n == "report" || forms::placeholder(prj, 0, n).is_some();
        let row = |n: &str| page(n) || headers.iter().any(|h| header_matches(h, n));
        let mut found = unfilled(texts(&layout.header), page);
        for name in unfilled(texts(&layout.row), row) {
            if !found.contains(&name) {
                found.push(name);
            }
        }
        for name in found.into_iter().map(|n| format!("{{{n}}}")) {
            v.push(match scheme {
                "" => openecraft_core::issue!(Severity::Warning, None, "Form of the report {}: nothing fills in the placeholder {}", title, name),
                _ => openecraft_core::issue!(Severity::Warning, None, "Scheme {} of the report {}: nothing fills in the placeholder {}", scheme, title, name),
            });
        }
    }
}

#[cfg(test)]
mod tests;
