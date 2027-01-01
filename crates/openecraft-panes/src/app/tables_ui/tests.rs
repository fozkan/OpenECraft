use super::*;

#[test]
fn a_column_that_can_be_edited_is_as_wide_as_its_field_not_as_its_heading() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut st = TablesUi::default();
    let ctx = egui::Context::default();
    let mut texts: Vec<(String, egui::Pos2)> = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(4000.0, 900.0))), ..Default::default() };
        let out = ctx.run_ui(input, |ui| _ = tables_pane(&mut session, &mut st, &[], ui));
        texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.pos)) } else { None }).collect();
        out.drop_without_applying_deltas();
    }
    let columns = st.kind.columns();
    // The headings stand in one line: the last text of each name that has the next heading beside it.
    let at = |c: usize| texts.iter().filter(|(t, _)| t == tr(columns[c].name)).map(|(_, p)| *p).max_by(|a, b| a.y.total_cmp(&b.y));
    let mut seen = 0;
    for c in (1..columns.len() - 1).filter(|&c| columns[c].editable) {
        let (Some(a), Some(b)) = (at(c), at(c + 1)) else { continue };
        if (a.y - b.y).abs() < 2.0 {
            seen += 1;
            assert!(b.x - a.x >= 130.0, "{}: {}", columns[c].name, b.x - a.x);
        }
    }
    assert!(seen > 0, "no column of {:?}", st.kind);
}
