//! What a recorded page was drawn from ([`State`] and the options): while none of it changes, the
//! scene of the page stays as it is and a pan or a zoom records nothing.

use openecraft_core::analysis::Analysis;
use openecraft_core::model::{PageKind, Project};
use openecraft_core::table::Table;
use std::sync::Arc;

/// All that `render::draw_page_with_core_labels` reads beside its options. The project (its pages,
/// library, layers, settings) and the device index are known by their numbers, the netlists,
/// connections and revision marks by the analysis, whose id changes with them; the core labels
/// follow from these. The palette and the view are none of it: the scene has inks and millimetres.
#[derive(Clone, PartialEq)]
pub struct State {
    shown: (u64, u64),
    analysis: u64,
    page: (usize, u64),
    /// The drawing of the page was loaded (`Opts::drawing_ready`).
    drawing: bool,
    report: Report,
    lang: openecraft_i18n::Lang,
    /// The settings of this computer, which the project falls back on.
    settings: u64,
}

/// The table of a report page: it may change under one analysis (the messages of the checks, which
/// come after it).
#[derive(Clone)]
struct Report(Option<Arc<Table>>);

impl PartialEq for Report {
    fn eq(&self, other: &Report) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}

impl State {
    /// The state page `page_i` is drawn from; `shown`: `Editor::shown_state`.
    pub fn of(shown: (u64, u64), prj: &Project, an: &Analysis, page_i: usize) -> State {
        let page = &prj.pages[page_i];
        let report = match page.kind {
            PageKind::Report(kind) if page.report.as_ref().is_none_or(|r| r.frozen.is_none()) => an.report(prj, kind),
            _ => None,
        };
        State {
            shown,
            analysis: an.id,
            page: (page_i, page.id),
            drawing: page.graphics_ready().is_some(),
            report: Report(report),
            lang: openecraft_i18n::lang(),
            settings: openecraft_core::settings::stamp(),
        }
    }
}
