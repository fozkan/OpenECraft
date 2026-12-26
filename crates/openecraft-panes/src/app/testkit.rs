//! Runs a pane in a test without the window: frames of its own, clicks on its texts.

/// One frame of `ctx`: what `draw` returns and the texts drawn with their places.
pub fn frame<R>(ctx: &egui::Context, events: Vec<egui::Event>, draw: &mut dyn FnMut(&mut egui::Ui) -> R) -> (R, Vec<(String, egui::Rect)>) {
    let mut out = None;
    // Two clicks one after the other are no double click.
    let time = Some(ctx.input(|i| i.time) + 0.2);
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 900.0))), events, time, ..Default::default() };
    let egui::FullOutput { shapes, mut textures_delta, .. } = ctx.run_ui(input, |ui| out = Some(draw(ui)));
    textures_delta.clear();
    let mut texts = Vec::new();
    for clipped in &shapes {
        texts_of(&clipped.shape, &mut texts);
    }
    (out.expect("drawn"), texts)
}

fn texts_of(shape: &egui::Shape, texts: &mut Vec<(String, egui::Rect)>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts_of(s, texts)),
        egui::Shape::Text(t) => texts.push((t.galley.text().to_string(), t.visual_bounding_rect())),
        _ => {}
    }
}

/// Clicks the first text that contains `text` with the keys `modifiers` held: what the frame of the release returns.
pub fn click<R>(ctx: &egui::Context, text: &str, modifiers: egui::Modifiers, draw: &mut dyn FnMut(&mut egui::Ui) -> R) -> R {
    click_nth(ctx, text, 0, egui::PointerButton::Primary, modifiers, draw)
}

/// [`click`] with a button on the text `n` (from 0) of those that contain `text`.
pub fn click_nth<R>(ctx: &egui::Context, text: &str, n: usize, button: egui::PointerButton, modifiers: egui::Modifiers, draw: &mut dyn FnMut(&mut egui::Ui) -> R) -> R {
    frame(ctx, Vec::new(), draw);
    let (_, texts) = frame(ctx, Vec::new(), draw);
    let pos = texts.iter().filter(|(t, _)| t.contains(text)).nth(n).unwrap_or_else(|| panic!("{text} is not among {:?}", texts.iter().map(|(t, _)| t).collect::<Vec<_>>())).1.center();
    let event = |pressed| egui::Event::PointerButton { pos, button, pressed, modifiers };
    frame(ctx, vec![egui::Event::PointerMoved(pos), egui::Event::ModifiersChanged(modifiers)], draw);
    frame(ctx, vec![event(true)], draw);
    frame(ctx, vec![event(false)], draw).0
}
