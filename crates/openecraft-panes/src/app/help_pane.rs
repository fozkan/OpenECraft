//! The Help pane (F1): the quick guide, the tutorial (`docs/tutorial.md`, rendered),
//! the keyboard shortcuts, the version, the version history (one page per version of
//! `CHANGELOG.md`, grouped by series: `whats_new`) and the legal texts (the legal
//! notice of who runs a web editor, the disclaimer, the privacy notice). F1 or the pane
//! menu › Help opens the tutorial chapter of the pane in use. The whole manual is there too
//! (`manual`), with a search that knows other names of the terms of the glossary (`glossary`).

use super::whats_new::{self, VERSION};
use super::*;
use crate::glossary::TERMS;
use crate::manual::{self, Kind};
use crate::shortcuts;
use openecraft_parts::changelog;
use openecraft_ui::table::{Column, Table};
use openecraft_ui::ui_kit::{card, card_header};

pub const PRODUCT: &str = "OpenECraft";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Guide,
    /// Chapter of the tutorial (index of its `##` heading; 0 is the introduction).
    Tutorial(usize),
    /// A page of the manual (index in `manual::pages`).
    Manual(usize),
    Glossary,
    Shortcuts,
    About,
    Legal,
    /// The version history: every version with its headlines.
    Versions,
    /// A version of the history (index in `whats_new::history`, newest first).
    Version(usize),
}

pub struct HelpUi {
    pub section: Section,
    pub scroll_top: bool,
    /// The legal notice of who runs this web editor, read when first shown.
    pub legal: Option<openecraft_parts::legal::LegalNotice>,
    /// What is searched for, and among which pages (`None`: all).
    pub query: String,
    pub kind: Option<Kind>,
    found: Option<(Asked, Vec<manual::Hit>)>,
    /// The terms on the page shown, by the page and the language.
    terms: Option<(usize, openecraft_i18n::Lang, Vec<usize>)>,
    /// The term in the window of its own (index in `glossary::TERMS`).
    pub term: Option<usize>,
}

/// What a search was made for.
type Asked = (String, Option<Kind>, openecraft_i18n::Lang);

impl Default for HelpUi {
    fn default() -> Self {
        HelpUi { section: Section::Guide, scroll_top: false, legal: None, query: String::new(), kind: None, found: None, terms: None, term: None }
    }
}

impl HelpUi {
    /// Shows a section from its start.
    pub fn open(&mut self, section: Section) {
        self.section = section;
        self.scroll_top = true;
    }

    /// Shows a page of the manual; the tutorial has its own section.
    pub fn open_page(&mut self, page: usize) {
        self.open(if page < chapters().len() { Section::Tutorial(page) } else { Section::Manual(page) });
    }

    /// The pages found for the query, searched again when it, the filter or the language changed.
    fn hits(&mut self) -> &[manual::Hit] {
        let asked: Asked = (self.query.trim().to_string(), self.kind, openecraft_i18n::lang());
        if self.found.as_ref().is_none_or(|(a, _)| *a != asked) {
            let hits = manual::search(&asked.0, asked.1);
            self.found = Some((asked, hits));
        }
        self.found.as_ref().map_or(&[], |(_, hits)| hits)
    }
}

/// The chapters of the tutorial, the first document of the manual; the first is its introduction.
pub fn chapters() -> &'static [manual::Page] {
    let pages = manual::pages();
    &pages[..pages.iter().position(|p| p.doc != 0).unwrap_or(pages.len())]
}

/// The tutorial chapter of a pane (by the number in its heading).
pub fn chapter_of(pane: Pane) -> usize {
    use ToolPane as T;
    match pane {
        Pane::Navigator(LeftTab::Pages) | Pane::Tool(T::PagePreview) => 2,
        Pane::Page | Pane::PageView(_) | Pane::Library | Pane::Navigator(LeftTab::Devices | LeftTab::Unplaced) | Pane::Properties => 3,
        Pane::Navigator(LeftTab::Connections | LeftTab::Cables | LeftTab::Harnesses) | Pane::Tool(T::Potentials | T::ConnectionClasses | T::Cables) => 4,
        Pane::Tool(T::Parts | T::DataPortal) => 5,
        Pane::Navigator(LeftTab::Strips) | Pane::Tool(T::TerminalStrips | T::Plugs) => 6,
        Pane::Navigator(LeftTab::Plc) | Pane::Tool(T::PlcOverview | T::PlcHardware) => 7,
        Pane::Navigator(LeftTab::Check) => 8,
        Pane::Tool(T::Reports | T::MonitoredParts | T::ReportBlocks | T::ReportDesigner | T::WorkingSections | T::Tables | T::BillOfMaterials | T::Forms) => 9,
        Pane::LayoutSpaces | Pane::LayoutView | Pane::LayoutProperties | Pane::WiringChecklist | Pane::WiringWorkbench | Pane::LightingView | Pane::Tool(T::Machining | T::Lighting | T::LightingResults | T::LightingYear) => 10,
        Pane::Navigator(LeftTab::Review) | Pane::Tool(T::Revisions | T::History | T::Compare | T::ChangeRequests | T::Branches | T::Git) => 12,
        Pane::Tool(T::Plugins) => 13,
        _ => 1,
    }
}

/// The chapter F1 opens: the one of the pane in use (`active`, else the document
/// `doc`); in the Help pane itself F1 keeps what it shows (`None`).
pub fn key_help(active: Option<Pane>, doc: Pane) -> Option<usize> {
    match active {
        Some(Pane::Tool(ToolPane::Help)) => None,
        other => Some(chapter_of(other.unwrap_or(doc))),
    }
}

/// Renders the Markdown of the manual and the changelog: headings, lists, paragraphs, the rows
/// of tables as paragraphs, code blocks, `code`, *emphasis*, **strong** and the text of [links](address).
pub fn markdown(ui: &mut egui::Ui, lines: &[&str]) {
    let mut para = String::new();
    let mut code = false;
    let flush = |ui: &mut egui::Ui, para: &mut String| {
        if !para.trim().is_empty() {
            ui.label(inline(ui, para.trim()));
            ui.add_space(4.0);
        }
        para.clear();
    };
    for line in lines {
        let t = line.trim_end();
        if t.trim_start().starts_with("```") {
            flush(ui, &mut para);
            code = !code;
            continue;
        }
        if code {
            ui.monospace(t);
            continue;
        }
        if let Some(h) = t.strip_prefix("### ").or_else(|| t.strip_prefix("#### ")) {
            flush(ui, &mut para);
            ui.label(RichText::new(link_texts(h).replace(['`', '*'], "")).strong());
        } else if t.starts_with("![") || t.starts_with("<!--") {
            // The pictures are on the website.
            flush(ui, &mut para);
        } else if t.starts_with('|') {
            flush(ui, &mut para);
            para = table_row(t);
            flush(ui, &mut para);
        } else if t.trim_start().starts_with("- ") || starts_numbered(t) {
            flush(ui, &mut para);
            para.push_str(t.trim_start());
        } else if t.is_empty() {
            flush(ui, &mut para);
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(t.trim());
        }
    }
    flush(ui, &mut para);
}

/// A row of a table as a line of text: its first cell in bold, then the others; empty for the line below the header.
pub fn table_row(line: &str) -> String {
    let mut cells = vec![String::new()];
    let mut chars = line.trim().trim_matches('|').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // A stroke of the text itself.
            '\\' if chars.peek() == Some(&'|') => cells.last_mut().expect("a cell").extend(chars.next()),
            '|' => cells.push(String::new()),
            c => cells.last_mut().expect("a cell").push(c),
        }
    }
    let cells: Vec<&str> = cells.iter().map(|c| c.trim()).collect();
    if cells.iter().all(|c| c.chars().all(|c| matches!(c, '-' | ':'))) {
        return String::new();
    }
    let rest: Vec<&str> = cells[1..].iter().copied().filter(|c| !c.is_empty()).collect();
    match (cells[0].is_empty(), rest.is_empty()) {
        (true, _) => rest.join(" – "),
        (false, true) => cells[0].to_string(),
        // Code keeps its own look: no stars around it.
        (false, false) if cells[0].contains(['`', '*']) => format!("{} – {}", cells[0], rest.join(" – ")),
        (false, false) => format!("**{}** – {}", cells[0], rest.join(" – ")),
    }
}

pub fn starts_numbered(t: &str) -> bool {
    let t = t.trim_start();
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    digits > 0 && t[digits..].starts_with(". ")
}

/// The text of a line without the addresses of its links: `[text](address)` → `text`.
pub fn link_texts(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let link = after.find("](").and_then(|mid| after[mid + 2..].find(')').map(|end| (mid, mid + 2 + end)));
        match link {
            Some((mid, end)) if !after[..mid].contains('[') => {
                out.push_str(&rest[..open]);
                out.push_str(&after[..mid]);
                rest = &after[end + 1..];
            }
            _ => {
                out.push_str(&rest[..=open]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A line with `code` (monospace), *emphasis* (italics) and **strong** text.
pub fn inline(ui: &egui::Ui, s: &str) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let body = egui::TextStyle::Body.resolve(ui.style());
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let color = ui.visuals().text_color();
    let strong = ui.visuals().strong_text_color();
    let s = link_texts(s);
    let text = s.strip_prefix("- ").map(|r| format!("•  {r}")).unwrap_or_else(|| s.clone());
    let mut code = false;
    for (i, part) in text.split('`').enumerate() {
        if i > 0 {
            code = !code;
        }
        if code {
            job.append(part, 0.0, egui::TextFormat::simple(mono.clone(), color));
            continue;
        }
        for (k, run) in part.split("**").enumerate() {
            let bold = k % 2 == 1;
            for (j, seg) in run.split('*').enumerate() {
                let italics = j % 2 == 1;
                let fmt = egui::TextFormat { italics, ..egui::TextFormat::simple(body.clone(), if bold || italics { strong } else { color }) };
                job.append(seg, 0.0, fmt);
            }
        }
    }
    job.wrap.max_width = ui.available_width();
    job
}

/// What the pane asks of the editor after drawing.
#[derive(Default)]
pub struct HelpOut {
    /// A link opened another section of the help: the pane is to be shown (as the one in use).
    pub show: bool,
    /// The settings of the keyboard shortcuts are to be opened.
    pub shortcuts: bool,
}

/// The Help pane. `editor`: the keyboard shortcuts and mouse gestures as they are set.
pub fn help_pane(editor: &Editor, st: &mut HelpUi, ui: &mut egui::Ui) -> HelpOut {
    let mut out = HelpOut::default();
    let chapters = chapters();
    egui::Panel::left("help_sections").resizable(true).default_size(220.0).show(ui, |ui| {
        search_field(st, ui);
        egui::ScrollArea::vertical().id_salt("help_sections").auto_shrink([false, false]).show(ui, |ui| {
            if !st.query.trim().is_empty() {
                hit_list(st, ui);
                return;
            }
            card(ui, |ui| {
                for (s, title) in [(Section::Guide, tr("Quick guide")), (Section::Shortcuts, tr("Keyboard shortcuts")), (Section::Glossary, tr("Glossary")), (Section::About, tr("About OpenECraft")), (Section::Legal, tr("Legal and privacy"))] {
                    if ui.selectable_label(st.section == s, title).clicked() {
                        st.section = s;
                        st.scroll_top = true;
                    }
                }
            });
            ui.add_space(6.0);
            card(ui, |ui| {
                card_header(ui, tr("Tutorial"));
                for (i, page) in chapters.iter().enumerate() {
                    let title = if i == 0 { tr("Introduction") } else { page.title.as_str() };
                    if ui.selectable_label(st.section == Section::Tutorial(i), title).clicked() {
                        st.section = Section::Tutorial(i);
                        st.scroll_top = true;
                    }
                }
            });
            ui.add_space(6.0);
            card(ui, |ui| {
                card_header(ui, tr("Manual"));
                manual_tree(st, ui);
            });
            ui.add_space(6.0);
            card(ui, |ui| {
                version_tree(st, ui);
            });
        });
    });
    egui::CentralPanel::default().show(ui, |ui| {
        let mut area = egui::ScrollArea::vertical().id_salt("help_text").auto_shrink([false, false]);
        if std::mem::take(&mut st.scroll_top) {
            area = area.vertical_scroll_offset(0.0);
        }
        area.show(ui, |ui| {
            // Lines of a readable length, within a narrow pane too.
            ui.set_max_width(ui.available_width().min(760.0));
            card(ui, |ui| match st.section {
                Section::Guide => out.show |= quick_guide(editor, st, ui),
                Section::Tutorial(i) | Section::Manual(i) => manual_page(st, ui, i),
                Section::Glossary => glossary_list(st, ui),
                Section::Shortcuts => out.shortcuts = shortcut_list(editor, ui),
                Section::About => {
                    ui.heading(PRODUCT);
                    ui.label(tr_fmt!("Version {}", env!("CARGO_PKG_VERSION")));
                    if let Some(build) = openecraft_core::store::cache::build_id().filter(|build| *build != env!("CARGO_PKG_VERSION")) {
                        ui.label(tr_fmt!("Build {}", build));
                    }
                    ui.label(tr("An open electrical CAE editor in the spirit of EPLAN Electric P8."));
                    ui.hyperlink("https://github.com/nilres/OpenECraft");
                }
                Section::Legal => {
                    let notice = st.legal.get_or_insert_with(openecraft_ui::io::site_legal);
                    openecraft_ui::legal::show(ui, notice, openecraft_ui::legal::Program::Editor);
                }
                Section::Versions => out.show |= version_overview(st, ui),
                Section::Version(i) => out.show |= version_page(st, ui, i),
            });
        });
    });
    term_window(st, ui.ctx());
    out
}

/// The field of the full-text search and the filter by the kind of page.
fn search_field(st: &mut HelpUi, ui: &mut egui::Ui) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let clear = !st.query.is_empty();
        let width = ui.available_width() - if clear { 28.0 } else { 0.0 };
        ui.add(egui::TextEdit::singleline(&mut st.query).id_salt("help_search").hint_text(tr("Search the manual")).desired_width(width.max(60.0)));
        if clear && icons::button(ui, Icon::Close, tr("Clear the search")).clicked() {
            st.query.clear();
        }
    });
    egui::ComboBox::from_id_salt("help_kind").width(ui.available_width()).selected_text(st.kind.map_or(tr("All pages"), Kind::title)).show_ui(ui, |ui| {
        ui.selectable_value(&mut st.kind, None, tr("All pages"));
        for kind in Kind::ALL {
            ui.selectable_value(&mut st.kind, Some(kind), kind.title());
        }
    });
    ui.add_space(4.0);
}

/// The most pages a search lists.
const HITS: usize = 60;

/// The pages found, the best first; a click opens one and keeps the list.
fn hit_list(st: &mut HelpUi, ui: &mut egui::Ui) {
    let shown = match st.section {
        Section::Tutorial(i) | Section::Manual(i) => Some(i),
        _ => None,
    };
    let (hits, pages) = (st.hits(), manual::pages());
    if hits.is_empty() {
        ui.weak(tr("No page has all these words."));
        return;
    }
    ui.weak(tr_fmt!("{} pages found", hits.len()));
    let mut open = None;
    for hit in hits.iter().take(HITS) {
        let page = &pages[hit.page];
        ui.add_space(4.0);
        if ui.selectable_label(shown == Some(hit.page), RichText::new(&page.title).strong()).clicked() {
            open = Some(hit.page);
        }
        if !page.first {
            ui.label(RichText::new(page.document_title()).small());
        }
        if let Some(term) = hit.term {
            ui.label(RichText::new(tr_fmt!("Here called: {}", tr(term.name))).small());
        }
        if !hit.excerpt.is_empty() {
            ui.label(RichText::new(&hit.excerpt).small().weak());
        }
    }
    if let Some(page) = open {
        st.open_page(page);
    }
}

/// The documents of the manual with their pages, without the tutorial, those of the kind chosen.
fn manual_tree(st: &mut HelpUi, ui: &mut egui::Ui) {
    let pages = manual::pages();
    let mut open = None;
    for (d, document) in manual::DOCUMENTS.iter().enumerate().skip(1).filter(|(_, d)| st.kind.is_none_or(|k| k == d.kind)) {
        let own: Vec<usize> = (0..pages.len()).filter(|&i| pages[i].doc == d).collect();
        let Some(&first) = own.first() else { continue };
        egui::CollapsingHeader::new(&pages[first].title).id_salt(("help_document", document.file)).show(ui, |ui| {
            for &i in &own {
                let title = if i == first { tr("Introduction") } else { pages[i].title.as_str() };
                if ui.selectable_label(st.section == Section::Manual(i), title).clicked() {
                    open = Some(i);
                }
            }
        });
    }
    if let Some(page) = open {
        st.open_page(page);
    }
}

/// A page of the manual with its address on the website and the terms of the glossary on it.
fn manual_page(st: &mut HelpUi, ui: &mut egui::Ui, i: usize) {
    let Some(page) = manual::pages().get(i) else { return };
    ui.heading(&page.title);
    ui.horizontal_wrapped(|ui| {
        let address = page.address();
        if ui.button(tr("Copy the address")).on_hover_text(&address).clicked() {
            ui.ctx().copy_text(address.clone());
        }
        ui.hyperlink_to(tr("Open on the website"), address);
    });
    let lang = openecraft_i18n::lang();
    if manual::language() != lang {
        ui.weak(tr("The manual is shown in English."));
    }
    ui.add_space(6.0);
    markdown(ui, &page.lines);
    if st.terms.as_ref().is_none_or(|(p, l, _)| (*p, *l) != (i, lang)) {
        st.terms = Some((i, lang, page.terms()));
    }
    let Some((_, _, terms)) = st.terms.as_ref().filter(|(_, _, terms)| !terms.is_empty()) else { return };
    ui.separator();
    ui.label(RichText::new(tr("Terms on this page")).strong());
    ui.horizontal_wrapped(|ui| {
        for &t in terms {
            if ui.link(tr(TERMS[t].name)).clicked() {
                st.term = Some(t);
            }
        }
    });
}

/// Every term with its meaning, in the order of the language; a click opens the term in its window.
fn glossary_list(st: &mut HelpUi, ui: &mut egui::Ui) {
    ui.heading(tr("Glossary"));
    let mut order: Vec<usize> = (0..TERMS.len()).collect();
    order.sort_by_cached_key(|&t| tr(TERMS[t].name).to_lowercase());
    for t in order {
        ui.add_space(6.0);
        if ui.link(RichText::new(tr(TERMS[t].name)).strong()).clicked() {
            st.term = Some(t);
        }
        ui.label(tr(TERMS[t].meaning));
    }
}

/// A term of the glossary in a window of its own, beside the page that uses it.
fn term_window(st: &mut HelpUi, ctx: &egui::Context) {
    let Some(term) = st.term.and_then(|t| TERMS.get(t)) else { return };
    let (mut open, mut search) = (true, false);
    egui::Window::new(tr(term.name)).id(egui::Id::unique("help_term")).open(&mut open).collapsible(false).default_width(320.0).show(ctx, |ui| {
        ui.label(tr(term.meaning));
        ui.add_space(6.0);
        ui.weak(tr_fmt!("Also called: {}", term.others().collect::<Vec<_>>().join(", ")));
        ui.add_space(6.0);
        search = ui.button(tr("Find in the manual")).clicked();
    });
    if search {
        st.query = tr(term.name).to_string();
        st.kind = None;
    }
    if !open {
        st.term = None;
    }
}

/// The versions in the list of sections: the overview, below it the series (`0.1`)
/// with their versions; the series of the version shown is open.
fn version_tree(st: &mut HelpUi, ui: &mut egui::Ui) {
    if ui.selectable_label(st.section == Section::Versions, RichText::new(tr("Version history")).strong()).clicked() {
        st.section = Section::Versions;
        st.scroll_top = true;
    }
    let history = whats_new::history();
    for (n, (series, versions)) in changelog::series(history).into_iter().enumerate() {
        let shown = matches!(st.section, Section::Version(i) if versions.contains(&i));
        let mut header = egui::CollapsingHeader::new(tr_fmt!("OpenECraft {}", series)).id_salt(("help_series", &series)).default_open(n == 0);
        if shown && st.scroll_top {
            header = header.open(Some(true));
        }
        header.show(ui, |ui| {
            for i in versions {
                if ui.selectable_label(st.section == Section::Version(i), whats_new::title(&history[i])).clicked() {
                    st.section = Section::Version(i);
                    st.scroll_top = true;
                }
            }
        });
    }
}

/// Every version with what its changes are about; a click opens its page (`true`).
fn version_overview(st: &mut HelpUi, ui: &mut egui::Ui) -> bool {
    ui.heading(tr("Version history"));
    ui.label(tr_fmt!("You use OpenECraft {}. Each version has a page with its changes.", VERSION));
    whats_new::english_note(ui);
    let history = whats_new::history();
    let mut open = None;
    for (series, versions) in changelog::series(history) {
        ui.add_space(8.0);
        ui.label(RichText::new(tr_fmt!("OpenECraft {}", series)).strong().size(16.0));
        for i in versions {
            ui.add_space(4.0);
            if ui.link(RichText::new(tr_fmt!("OpenECraft {}", whats_new::title(&history[i]))).strong()).clicked() {
                open = Some(i);
            }
            for headline in history[i].headlines() {
                ui.label(format!("•  {headline}"));
            }
        }
    }
    if let Some(i) = open {
        st.open(Section::Version(i));
    }
    open.is_some()
}

/// The changes of a version, with the ways to the newer and the older one; `true` when one was taken.
fn version_page(st: &mut HelpUi, ui: &mut egui::Ui, i: usize) -> bool {
    let history = whats_new::history();
    let Some(release) = history.get(i) else { return false };
    ui.heading(tr_fmt!("OpenECraft {}", release.version));
    match &release.date {
        Some(date) => ui.label(tr_fmt!("Released on {}", date)),
        None => ui.label(tr("In development: not released yet")),
    };
    whats_new::english_note(ui);
    ui.add_space(6.0);
    whats_new::changes(ui, release);
    ui.add_space(8.0);
    ui.separator();
    let mut go = None;
    ui.horizontal(|ui| {
        if i > 0 && ui.button(tr_fmt!("Newer version: {}", history[i - 1].version)).clicked() {
            go = Some(Some(i - 1));
        }
        if i + 1 < history.len() && ui.button(tr_fmt!("Older version: {}", history[i + 1].version)).clicked() {
            go = Some(Some(i + 1));
        }
        if ui.button(tr("Version history")).clicked() {
            go = Some(None);
        }
    });
    if let Some(version) = go {
        st.open(version.map_or(Section::Versions, Section::Version));
    }
    go.is_some()
}

/// The first hour in eight steps, each with a link to its tutorial chapter; `true` when one was opened.
fn quick_guide(editor: &Editor, st: &mut HelpUi, ui: &mut egui::Ui) -> bool {
    ui.label(tr("The ribbon: File opens, saves, imports, exports and prints; the tabs hold the commands by topic. Alt shows the key tips, Ctrl+Shift+P finds any command, F6 moves between the panes, F1 opens the help of the pane in use."));
    ui.add_space(6.0);
    ui.label(RichText::new(tr("The first hour")).strong());
    let sc = &editor.shortcuts;
    let place = tr_fmt!("3. Insert › Insert center ({}): search a symbol and click into the page to place it. Select a coil, then place contacts: they are assigned to it and numbered.", sc.cmd_text(Cmd::InsertCenter));
    let wires = tr_fmt!("4. Draw wires with the wire tool ({}); they end on connection points. Potentials and interruption points name the nets across pages.", sc.cmd_text(Cmd::WireTool));
    let steps: [(String, usize); 8] = [
        (tr("1. File › New creates a project (or open the demo from the welcome page).").to_string(), 1),
        (tr("2. Home › Page adds pages; the page properties give them a structure (=A1 +CAB1).").to_string(), 2),
        (place, 3),
        (wires, 4),
        (tr("5. Assign parts in the properties (Parts tab) or with Devices › Part selection.").to_string(), 5),
        (tr("6. Project data › Check: the Messages pane lists what is missing; a click shows the place.").to_string(), 8),
        (tr("7. Project data › Reports: device list, bill of materials, terminals and more, inserted as report pages.").to_string(), 9),
        (tr("8. File › Export and Print: PDF, DXF / DWG, SVG and the production data.").to_string(), 11),
    ];
    let chapters = chapters();
    let mut open = None;
    for (text, chapter) in &steps {
        ui.label(text);
        if let Some(page) = chapters.get(*chapter) {
            if ui.link(tr_fmt!("Tutorial: {}", page.title)).clicked() {
                open = Some(*chapter);
            }
        }
        ui.add_space(4.0);
    }
    ui.add_space(4.0);
    ui.weak(tr("The tutorial goes on with terminals, PLC, the panel layout, revisions and automation."));
    if let Some(chapter) = open {
        st.open(Section::Tutorial(chapter));
    }
    open.is_some()
}

/// The keyboard shortcuts and mouse gestures; `true` when their settings are to be opened.
fn shortcut_list(editor: &Editor, ui: &mut egui::Ui) -> bool {
    let sc = &editor.shortcuts;
    let configured: Vec<(String, &str)> = shortcuts::binding_ids().into_iter().map(|id| (sc.text(id), tr(shortcuts::title(id)))).filter(|(k, _)| !k.is_empty()).collect();
    // The mouse gestures and modifiers as set in Keys and gestures.
    let g = &editor.gestures;
    let mouse = crate::gestures::MouseAction::ALL.into_iter().filter_map(|a| {
        let keys: Vec<String> = g.mouse(a).iter().map(crate::gestures::Binding::text).collect();
        (!keys.is_empty()).then(|| (format!("{} ({})", keys.join(" / "), tr(a.kind().title())), tr(a.title())))
    });
    let mods = crate::gestures::Role::ALL.into_iter().filter_map(|r| g.modifier(r).map(|m| (m.name().to_string(), tr(r.title()))));
    let fixed: Vec<(String, &str)> = [(tr("Esc"), tr("Cancel / select tool / clear selection")), ("Alt / F10", tr("Key tips of the ribbon"))]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    let rows: Vec<(String, &str)> = configured.into_iter().chain(mouse).chain(mods).chain(fixed).collect();
    let cols = [Column::new("key", tr("Key or gesture")), Column::new("command", tr("Command"))];
    let mut table = Table::new(ui, "help_keys", &cols).max_height(360.0).scrolled();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => rows.iter().take(500).map(|(k, _)| k.as_str()).collect(),
                _ => rows.iter().take(500).map(|(_, v)| *v).collect(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, rows.iter().map(|(k, _)| k.as_str())),
            _ => table.fit_content(ui, col, rows.iter().map(|(_, v)| *v)),
        }
    }
    let mut order: Vec<usize> = (0..rows.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| if sort.column == 0 { rows[i].0.as_str() } else { rows[i].1 };
            sort.compare(cell(a), cell(b))
        });
    }
    table.show(ui, order.len(), |_, _| {}, |_, mut row| {
        let (k, v) = &rows[order[row.index()]];
        row.col(|ui| {
            ui.label(RichText::new(k).monospace());
        });
        row.col(|ui| {
            ui.label(*v);
        });
    });
    ui.add_space(8.0);
    ui.button(tr("Keyboard shortcuts…")).clicked()
}
