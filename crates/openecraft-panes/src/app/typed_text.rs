//! Text fields over values the project normalises (trimmed texts, lists of tags), shared by the panes.

/// A single-line field over `value`, the text as the project holds it: `norm` of what was typed
/// (trimmed, tags joined by blanks). While the field has the focus it shows the text as typed, kept
/// in egui's temporary memory, so that a blank typed between two words survives the trimming of
/// each frame; a typed text that no longer means `value` (undo, another item, a change from
/// elsewhere) gives way to it. Gives the text as typed when it changed in this frame.
pub fn typed_text(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, value: &str, norm: impl Fn(&str) -> String, hint: &str, width: f32) -> (egui::Response, Option<String>) {
    let id = ui.make_persistent_id(salt);
    let typed = id.with("typed");
    let mut text = ui.data(|d| d.get_temp::<String>(typed)).filter(|t| norm(t) == value).unwrap_or_else(|| value.to_string());
    let r = ui.add(egui::TextEdit::singleline(&mut text).id(id).hint_text(hint).desired_width(width));
    let changed = r.changed().then(|| text.clone());
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(typed, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(typed));
    }
    (r, changed)
}

/// The device tags of a text, separated by blanks.
pub fn parse_tags(text: &str) -> Vec<String> {
    text.split_whitespace().map(String::from).collect()
}

#[cfg(test)]
mod tests;
