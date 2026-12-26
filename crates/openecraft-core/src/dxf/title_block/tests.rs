use super::*;

#[test]
fn placeholders_are_shown_in_angle_brackets_and_come_back() {
    for (form, drawing) in [
        ("{page.description}", "<page.description>"),
        ("{sheet} / {sheets}", "<sheet> / <sheets>"),
        ("{prop:project.customer}", "<prop:project.customer>"),
        ("{rev.2.name}", "<rev.2.name>"),
    ] {
        assert_eq!(shown_text(form), drawing);
        assert_eq!(form_text(drawing), form);
    }
    for text in ["a < b > c", "<b>", "{{page}}", "<", "{open"] {
        assert_eq!((shown_text(text).as_str(), form_text(text).as_str()), (text, text));
    }
}

#[test]
fn the_frame_and_the_grid_are_drawn_when_wanted() {
    let prj = crate::sample::demo_project();
    let items = &crate::forms::builtin()[0].items;
    let layers = |guides: Option<Guides>| {
        let dxf = title_block_dxf(items, &[], guides);
        [HELP_LAYER, GRID_LAYER].map(|layer| dxf.contains(&format!("\n8\n{layer}\n")))
    };
    for (frame, grid) in [(true, true), (true, false), (false, true), (false, false)] {
        assert_eq!(layers(Some(Guides { prj: &prj, page: 0, frame, grid })), [frame, grid]);
    }
    assert_eq!(layers(None), [false, false]);
}
