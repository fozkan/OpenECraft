//! The Optimize terminals drawn in pieces dialog (roadmap F08.9): the parts of the terminals and what is kept. The run
//! itself is the command `optimize_terminals`.

use openecraft_api::Plugins;
use openecraft_core::model::Project;
use openecraft_core::parts::{self, PartsDb};
use openecraft_core::strips;
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

/// The kinds of terminals that can get a part, with the parameter of the command.
const KINDS: [(&str, &str); 4] = [("part", tr_const!("Terminals")), ("part_n", tr_const!("N terminals")), ("part_pe", tr_const!("PE terminals")), ("part_shield", tr_const!("Shield terminals"))];

#[derive(Clone, Debug, PartialEq)]
pub struct OptimizeUi {
    /// The number of the open project the strip is of, set by the window.
    pub project: Option<u32>,
    pub strip: String,
    /// The marked terminals; empty: all of the strip that are drawn in pieces.
    pub ids: Vec<u64>,
    /// The parts of [`KINDS`], empty where the terminals keep theirs.
    pub parts: [String; 4],
    /// Connection points of a terminal whose part names none (0: not given).
    pub points: u32,
    pub keep_designations: bool,
    pub keep_points: bool,
    pub sort_connected: bool,
    pub sort_pe: bool,
    /// What the command would do with these settings, for the generation of the project and the arguments it was asked with.
    preview: Option<(u64, Value, Result<Value, String>)>,
    /// The terminal parts that can be chosen, with their descriptions.
    choices: Vec<(String, String)>,
}

impl OptimizeUi {
    pub fn new(prj: &Project, strip: &str, ids: Vec<u64>) -> OptimizeUi {
        let db = PartsDb::default();
        let fits = |p: &parts::Part| strips::is_terminal_part(p) && p.functions.iter().all(|f| f.designation.trim().is_empty()) && !strips::distributed::points_of(prj, &db, &p.number).is_empty();
        let choices = parts::group_choices(&prj.parts, None, "Terminals").into_iter().filter(|p| fits(p)).map(|p| (p.number.clone(), p.description.clone())).collect();
        OptimizeUi { project: None, strip: strip.to_string(), ids, parts: Default::default(), points: 0, keep_designations: true, keep_points: true, sort_connected: false, sort_pe: false, preview: None, choices }
    }

    /// The arguments of `optimize_terminals` for these settings.
    fn args(&self) -> Value {
        let mut out = json!({
            "strip": self.strip, "keep_designations": self.keep_designations, "keep_point_designations": self.keep_points,
            "sort_connected": self.sort_connected, "sort_pe": self.sort_connected && self.sort_pe
        });
        if !self.ids.is_empty() {
            out["ids"] = json!(self.ids);
        }
        if self.points > 0 {
            out["points"] = json!(self.points);
        }
        for ((name, _), part) in KINDS.iter().zip(&self.parts).filter(|(_, part)| !part.is_empty()) {
            out[*name] = json!(part);
        }
        out
    }

    /// Asks the command what it would change, once for each state of the project and the settings.
    fn look(&mut self, prj: &Project, generation: u64, plugins: &Plugins) -> &Result<Value, String> {
        let args = self.args();
        if !self.preview.as_ref().is_some_and(|(at, asked, _)| *at == generation && *asked == args) {
            let mut ask = args.clone();
            ask["dry_run"] = json!(true);
            let command = plugins.command("optimize_terminals").ok_or_else(|| tr_fmt!("Unknown command: {}", "optimize_terminals"));
            let answer = command.and_then(|c| plugins.run(c, &mut prj.clone(), ask.as_object().expect("arguments")));
            self.preview = Some((generation, args, answer));
        }
        &self.preview.as_ref().expect("asked above").2
    }

    /// The contents of the dialog; gives the arguments of the command when it is to run. `generation`: that of `prj`.
    pub fn ui(&mut self, ui: &mut egui::Ui, prj: &Project, generation: u64, plugins: &Plugins) -> Option<Value> {
        ui.label(if self.ids.is_empty() { tr_fmt!("All terminals of {} that are drawn in pieces", self.strip) } else { tr_fmt!("The {} marked terminals of {}", self.ids.len(), self.strip) });
        ui.add_space(4.0);
        egui::Grid::new("optimize_terminals").num_columns(2).show(ui, |ui| {
            for ((name, title), part) in KINDS.iter().zip(&mut self.parts) {
                ui.label(tr(title));
                let keep = tr("Keep their part");
                egui::ComboBox::from_id_salt(name).selected_text(if part.is_empty() { keep } else { part.as_str() }).width(230.0).show_ui(ui, |ui| {
                    ui.selectable_value(part, String::new(), keep);
                    for (number, description) in &self.choices {
                        ui.selectable_value(part, number.clone(), number.as_str()).on_hover_text(description.as_str());
                    }
                });
                ui.end_row();
            }
            ui.label(tr("Connection points"));
            ui.add(egui::DragValue::new(&mut self.points).range(0..=100).clamp_existing_to_range(false)).on_hover_text(tr("Of a terminal whose part names none; 0: not given"));
            ui.end_row();
        });
        ui.checkbox(&mut self.keep_designations, tr("Keep the terminal designations")).on_hover_text(tr("Only terminals of one designation are put together; otherwise all that are connected are collected anew and numbered"));
        ui.checkbox(&mut self.keep_points, tr("Keep the connection point designations")).on_hover_text(tr("Only connected points without a designation get one; otherwise all are given anew"));
        ui.checkbox(&mut self.sort_connected, tr("Put connected terminals side by side"));
        ui.add_enabled(self.sort_connected, egui::Checkbox::new(&mut self.sort_pe, tr("Also the PE terminals")));
        ui.separator();
        let ready = match self.look(prj, generation, plugins) {
            Err(problem) => {
                ui.colored_label(crate::style::error(), problem.as_str());
                false
            }
            Ok(answer) => {
                let lines = changes(answer);
                if lines.is_empty() {
                    ui.weak(tr("Nothing changes"));
                }
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    for line in lines.iter().chain(&left_out(answer)) {
                        ui.label(line);
                    }
                });
                !lines.is_empty()
            }
        };
        let run = ui.add_enabled(ready, egui::Button::new(tr("Optimize"))).clicked();
        run.then(|| self.args())
    }
}

/// What the answer of the command says it changes, a line per terminal.
fn changes(answer: &Value) -> Vec<String> {
    let list = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
    let made = answer["optimized"].as_array().into_iter().flatten().filter(|m| m["changed"] == true);
    let mut out: Vec<String> = made
        .map(|m| tr_fmt!("{} › {}: drawings {}, connection points {}, part {}", list(&m["was"]), m["key"].as_str().unwrap_or_default(), m["drawings"], list(&m["points"]), m["part"].as_str().filter(|p| !p.is_empty()).unwrap_or("–")))
        .collect();
    if let Some(n) = answer["jumpers_made"].as_u64().filter(|n| *n > 0) {
        out.push(tr_fmt!("New jumpers: {}", n));
    }
    if answer["order_changed"] == true {
        out.push(tr("The order of the terminals on the strip changes").into());
    }
    out
}

/// What the answer of the command says about the terminals it left as they are.
pub fn left_out(answer: &Value) -> Option<String> {
    let left: Vec<String> = answer["left_out"].as_array()?.iter().map(|l| format!("{}: {}", l["key"].as_str().unwrap_or_default(), l["reason"].as_str().unwrap_or_default())).collect();
    (!left.is_empty()).then(|| tr_fmt!("Not optimized: {}", left.join("; ")))
}

#[cfg(test)]
mod tests;
