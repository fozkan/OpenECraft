//! The Help pane (F1): the quick guide, the tutorial (`docs/tutorial.md`, rendered),
//! the keyboard shortcuts, the version, the version history (one page per version of
//! `CHANGELOG.md`, grouped by series: `whats_new`) and the legal texts (the legal
//! notice of who runs a web editor, the disclaimer, the privacy notice). F1 or the pane
//! menu › Help opens the tutorial chapter of the pane in use.

use super::whats_new::{self, VERSION};
use super::*;
use crate::shortcuts;
use openecraft_parts::changelog;
use openecraft_ui::ui_kit::{card, card_header};

pub const TUTORIAL: &str = include_str!("../../../../docs/tutorial.md");
pub const PRODUCT: &str = "OpenECraft";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Guide,
    /// Chapter of the tutorial (index of its `##` heading; 0 is the introduction).
    Tutorial(usize),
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
}

impl Default for HelpUi {
    fn default() -> Self {
        HelpUi { section: Section::Guide, scroll_top: false, legal: None }
    }
}

impl HelpUi {
    /// Shows a section from its start.
    pub fn open(&mut self, section: Section) {
        self.section = section;
        self.scroll_top = true;
    }
}

/// The chapters of the tutorial: heading and lines.
pub fn chapters() -> Vec<(String, Vec<&'static str>)> {
    let mut out: Vec<(String, Vec<&'static str>)> = vec![(String::new(), Vec::new())];
    for line in TUTORIAL.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            out.push((h.trim().to_string(), Vec::new()));
        } else if let Some(h) = line.strip_prefix("# ") {
            out[0].0 = h.trim().to_string();
        } else if let Some(last) = out.last_mut() {
            last.1.push(line);
        }
    }
    out
}

/// The tutorial chapter of a pane (by the number in its heading).
pub fn chapter_of(pane: Pane) -> usize {
    use ToolPane as T;
    match pane {
        Pane::Navigator(LeftTab::Pages) => 2,
        Pane::Page | Pane::PageView(_) | Pane::Library | Pane::Navigator(LeftTab::Devices | LeftTab::Unplaced) | Pane::Properties => 3,
        Pane::Navigator(LeftTab::Connections | LeftTab::Cables) | Pane::Tool(T::Potentials | T::ConnectionClasses | T::Cables) => 4,
        Pane::Tool(T::Parts | T::DataPortal) => 5,
        Pane::Navigator(LeftTab::Strips) | Pane::Tool(T::TerminalStrips | T::Plugs) => 6,
        Pane::Navigator(LeftTab::Plc) | Pane::Tool(T::PlcOverview | T::PlcHardware) => 7,
        Pane::Navigator(LeftTab::Check) => 8,
        Pane::Tool(T::Reports | T::ReportBlocks | T::ReportDesigner | T::WorkingSections | T::Tables | T::Forms) => 9,
        Pane::LayoutSpaces | Pane::LayoutView | Pane::LayoutProperties | Pane::WiringChecklist | Pane::WiringWorkbench | Pane::LightingView | Pane::Tool(T::Lighting | T::LightingResults | T::LightingYear) => 10,
        Pane::Navigator(LeftTab::Review) | Pane::Tool(T::Revisions | T::Compare | T::ChangeRequests | T::Branches | T::Git) => 12,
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

/// Renders the Markdown of the tutorial and the changelog: headings, lists, paragraphs,
/// code blocks, `code`, *emphasis*, **strong** and the text of [links](address).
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
        if let Some(h) = t.strip_prefix("### ") {
            flush(ui, &mut para);
            ui.label(RichText::new(h).strong());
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
        egui::ScrollArea::vertical().id_salt("help_sections").auto_shrink([false, false]).show(ui, |ui| {
            card(ui, |ui| {
                for (s, title) in [(Section::Guide, tr("Quick guide")), (Section::Shortcuts, tr("Keyboard shortcuts")), (Section::About, tr("About OpenECraft")), (Section::Legal, tr("Legal and privacy"))] {
                    if ui.selectable_label(st.section == s, title).clicked() {
                        st.section = s;
                        st.scroll_top = true;
                    }
                }
            });
            ui.add_space(6.0);
            card(ui, |ui| {
                card_header(ui, tr("Tutorial"));
                for (i, (title, _)) in chapters.iter().enumerate() {
                    let title = if i == 0 { tr("Introduction").to_string() } else { title.clone() };
                    if ui.selectable_label(st.section == Section::Tutorial(i), title).clicked() {
                        st.section = Section::Tutorial(i);
                        st.scroll_top = true;
                    }
                }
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
                Section::Tutorial(i) => {
                    if let Some((title, lines)) = chapters.get(i) {
                        ui.heading(title);
                        markdown(ui, lines);
                    }
                }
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
    out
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
        if let Some((title, _)) = chapters.get(*chapter) {
            if ui.link(tr_fmt!("Tutorial: {}", title)).clicked() {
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
    egui::ScrollArea::horizontal().id_salt("help_keys_h").auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new("help_keys").striped(true).show(ui, |ui| {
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
            for (k, v) in configured.into_iter().chain(mouse).chain(mods).chain(fixed) {
                ui.label(RichText::new(k).monospace());
                ui.label(v);
                ui.end_row();
            }
        });
    });
    ui.add_space(8.0);
    ui.button(tr("Keyboard shortcuts…")).clicked()
}
