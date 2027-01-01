use super::*;
// uses of the module

#[test]
fn tutorial_has_thirteen_numbered_chapters() {
    let chapters = chapters();
    assert_eq!(chapters.len(), 14, "introduction and 13 chapters");
    for (i, page) in chapters.iter().enumerate().skip(1) {
        let title = &page.title;
        assert!(title.starts_with(&format!("{i}. ")), "chapter {i}: {title}");
    }
}

#[test]
fn f1_opens_the_chapter_of_the_pane_in_use() {
    let chapters = chapters();
    let chapter = |active| key_help(active, Pane::Page).map(|c| chapters[c].title.clone()).unwrap_or_default();
    assert!(chapter(Some(Pane::Tool(ToolPane::Reports))).starts_with("9."));
    assert!(chapter(Some(Pane::Tool(ToolPane::WorkingSections))).starts_with("9."));
    assert!(chapter(Some(Pane::Navigator(LeftTab::Check))).starts_with("8."));
    assert!(chapter(Some(Pane::LayoutView)).starts_with("10."));
    // Nothing clicked yet: the document worked in.
    assert!(chapter(None).starts_with("3."));
    // In the Help pane F1 keeps the chapter shown.
    assert_eq!(key_help(Some(Pane::Tool(ToolPane::Help)), Pane::Page), None);
}

#[test]
fn links_show_their_text() {
    assert_eq!(link_texts("see the [tutorial](docs/tutorial.md#9-reports)."), "see the tutorial.");
    assert_eq!(link_texts("a [b](c) and [d](e#f), #217"), "a b and d, #217");
    // Brackets that are no link stay.
    assert_eq!(link_texts("[x] and [y"), "[x] and [y");
    assert_eq!(link_texts("[[a](b)"), "[a");
}

#[test]
fn the_pane_opens_its_sections_without_the_app_and_gives_back_what_the_window_does() {
    use super::test_steps::click;
    let ctx = egui::Context::default();
    let editor = Editor::default();
    let mut st = HelpUi::default();
    // A link of the quick guide shows the pane at the chapter, a click in the list of sections only selects.
    let link = tr_fmt!("Tutorial: {}", chapters()[1].title);
    assert!(click(&ctx, &link, |ui| help_pane(&editor, &mut st, ui)).show);
    assert_eq!(st.section, Section::Tutorial(1));
    let out = click(&ctx, tr("Keyboard shortcuts"), |ui| help_pane(&editor, &mut st, ui));
    assert_eq!((st.section, out.show, out.shortcuts), (Section::Shortcuts, false, false));
    assert!(click(&ctx, tr("Keyboard shortcuts…"), |ui| help_pane(&editor, &mut st, ui)).shortcuts);
    // The page of the oldest version has the way to the one after it.
    let history = super::whats_new::history();
    let oldest = history.len() - 1;
    st.open(Section::Version(oldest));
    let newer = tr_fmt!("Newer version: {}", history[oldest - 1].version);
    assert!(click(&ctx, &newer, |ui| help_pane(&editor, &mut st, ui)).show);
    assert_eq!(st.section, Section::Version(oldest - 1));
}

#[test]
fn the_search_opens_a_page_and_a_term_opens_in_its_window() {
    use super::test_steps::click;
    let ctx = egui::Context::default();
    let editor = Editor::default();
    let mut st = HelpUi::default();
    st.query = "off-page connector".into();
    let hit = openecraft_panes::manual::search(&st.query, None)[0].page;
    let title = openecraft_panes::manual::pages()[hit].title.clone();
    click(&ctx, &title, |ui| help_pane(&editor, &mut st, ui));
    assert!(matches!(st.section, Section::Manual(i) | Section::Tutorial(i) if i == hit));
    // The list of the hits stays beside the page, which names its terms.
    assert_eq!(st.query, "off-page connector");
    st.query.clear();
    st.open(Section::Glossary);
    click(&ctx, tr("Interruption point"), |ui| help_pane(&editor, &mut st, ui));
    assert_eq!(st.term.map(|t| openecraft_panes::glossary::TERMS[t].name), Some("Interruption point"));
    click(&ctx, tr("Find in the manual"), |ui| help_pane(&editor, &mut st, ui));
    assert_eq!(st.query, tr("Interruption point"));
}

#[test]
fn a_row_of_a_table_is_a_line_of_text() {
    assert_eq!(table_row("| Key | What | |"), "**Key** – What");
    assert_eq!(table_row("| `a\\|b` | one | two |"), "`a|b` – one – two");
    assert_eq!(table_row("| --- | :-- |"), "");
}
