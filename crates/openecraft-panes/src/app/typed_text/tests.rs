use super::*;
// uses of the module


#[test]
fn tags_are_the_words_of_the_text() {
    assert_eq!(parse_tags(" -MB1  -MB2 "), ["-MB1", "-MB2"]);
    assert_eq!(parse_tags("-MB1 "), ["-MB1"]);
    assert!(parse_tags("  ").is_empty());
}

#[test]
fn a_focused_field_keeps_the_text_as_typed() {
    let ctx = egui::Context::default();
    let id = std::cell::Cell::new(egui::Id::NULL);
    let frame = |ctx: &egui::Context, value: &str, focus: bool| {
        let mut out = None;
        ctx.run_ui(Default::default(), |ui| {
            let (r, typed) = typed_text(ui, "field", value, |t| parse_tags(t).join(" "), "", 90.0);
            if focus {
                r.request_focus();
            }
            id.set(r.id);
            out = typed;
        })
        .drop_without_applying_deltas();
        out
    };
    frame(&ctx, "-MB1", true);
    frame(&ctx, "-MB1", true);
    // What the user typed this far: the project holds the tags, the field the text.
    ctx.data_mut(|d| d.insert_temp(id.get().with("typed"), "-MB1 ".to_string()));
    frame(&ctx, "-MB1", true);
    assert_eq!(ctx.data(|d| d.get_temp::<String>(id.get().with("typed"))).as_deref(), Some("-MB1 "), "shown as typed while focused");
    // The project changed under the field (undo, a change from elsewhere): its value is shown, not what was typed for the old one.
    frame(&ctx, "-MB2", true);
    assert_eq!(ctx.data(|d| d.get_temp::<String>(id.get().with("typed"))).as_deref(), Some("-MB2"), "the typed text gives way to another value");
    ctx.memory_mut(|m| m.surrender_focus(id.get()));
    frame(&ctx, "-MB1", false);
    assert_eq!(ctx.data(|d| d.get_temp::<String>(id.get().with("typed"))), None, "dropped without the focus");
}
