//! The command line: a command is typed by its name (the id), a short alias or a word of
//! its title, `l` for the line tool, `rec` for the rectangle, `save`. No UI code: the
//! editor shows the field and runs the command [`best`] returns.

use crate::commands::{self, Cmd, Def};

/// Short aliases in the manner of other CAD programs. An alias is lower case, unique
/// and not the id of another command.
pub const ALIASES: &[(&str, Cmd)] = &[
    ("l", Cmd::LineTool),
    ("rec", Cmd::RectTool),
    ("c", Cmd::CircleTool),
    ("el", Cmd::EllipseTool),
    ("a", Cmd::ArcTool),
    ("pl", Cmd::PolylineTool),
    ("pol", Cmd::PolygonTool),
    ("t", Cmd::TextTool),
    ("w", Cmd::WireTool),
    ("j", Cmd::JunctionTool),
    ("co", Cmd::Copy),
    ("cp", Cmd::Copy),
    ("x", Cmd::Cut),
    ("m", Cmd::MoveBy),
    ("ro", Cmd::Rotate),
    ("mi", Cmd::Mirror),
    ("e", Cmd::Delete),
    ("del", Cmd::Delete),
    ("al", Cmd::Align),
    ("u", Cmd::Undo),
    ("re", Cmd::Redo),
    ("sel", Cmd::SelectTool),
    ("all", Cmd::SelectAll),
    ("f", Cmd::Find),
    ("ze", Cmd::FitPage),
    ("za", Cmd::ZoomActual),
    ("zi", Cmd::ZoomIn),
    ("zo", Cmd::ZoomOut),
    ("gr", Cmd::Grid),
    ("pr", Cmd::Properties),
    ("new", Cmd::NewProject),
    ("op", Cmd::Open),
    ("sa", Cmd::Save),
    ("pri", Cmd::PrintAll),
    ("dal", Cmd::DimAligned),
    ("dh", Cmd::DimHorizontal),
    ("dv", Cmd::DimVertical),
    ("dimr", Cmd::DimRadius),
    ("dimd", Cmd::DimDiameter),
    ("dima", Cmd::DimAngle),
    ("dimc", Cmd::DimChain),
    ("dimb", Cmd::DimBaseline),
    ("pg", Cmd::NewSchematicPage),
    ("sec", Cmd::SecondPageRight),
    ("sect", Cmd::ModelViewSection),
];

/// The aliases of a command.
pub fn aliases(cmd: Cmd) -> Vec<&'static str> {
    ALIASES.iter().filter(|(_, c)| *c == cmd).map(|(a, _)| *a).collect()
}

/// What a typed text names: a command of the editor or the command of a plugin with
/// this index in the names handed to [`matches`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Cmd(Cmd),
    Plugin(usize),
}

/// The commands for the typed `text`, the best first: an alias, then the id (`new_page`,
/// also typed `new page`), then the start of an id, of an alias or of the title, then a
/// word of the title or the id, then any text of it. `label` gives the translated
/// title; `plugins` are the names of the commands of the plugins (`align_items`), matched
/// by name the same way after the commands of the editor. Equal matches keep the order of
/// the tables.
pub fn matches(text: &str, label: impl Fn(&Def) -> String, plugins: &[&str]) -> Vec<Hit> {
    let q = text.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let id_q = q.replace(' ', "_");
    let mut scored: Vec<(u32, Hit)> = Vec::new();
    for d in commands::ALL {
        let title = label(d).to_lowercase();
        let words = || d.id.split('_').chain(title.split(|c: char| !c.is_alphanumeric()));
        let score = if aliases(d.cmd).contains(&q.as_str()) {
            1000
        } else if d.id == id_q {
            950
        } else if title == q {
            900
        } else if d.id.starts_with(&id_q) || title.starts_with(&q) {
            500
        } else if aliases(d.cmd).iter().any(|a| a.starts_with(&q)) {
            400
        } else if words().any(|w| w.starts_with(&q)) {
            300
        } else if d.id.contains(&id_q) || title.contains(&q) {
            100
        } else {
            continue;
        };
        scored.push((score, Hit::Cmd(d.cmd)));
    }
    for (i, name) in plugins.iter().enumerate() {
        let name = name.to_lowercase();
        let score = if name == id_q {
            950
        } else if name.starts_with(&id_q) {
            500
        } else if name.split('_').any(|w| w.starts_with(&q)) {
            300
        } else if name.contains(&id_q) {
            100
        } else {
            continue;
        };
        scored.push((score, Hit::Plugin(i)));
    }
    scored.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
    scored.into_iter().map(|(_, c)| c).collect()
}

/// The command a typed text runs: the best of [`matches`].
pub fn best(text: &str, label: impl Fn(&Def) -> String, plugins: &[&str]) -> Option<Hit> {
    matches(text, label, plugins).first().copied()
}

#[cfg(test)]
mod tests;
