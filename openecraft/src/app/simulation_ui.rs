use super::*;
use openecraft_core::model::page_graphics::drawings_read;
use openecraft_canvas::simulation::reading_ui;
use openecraft_core::simulation::{scenario, snapshot};
use openecraft_session::simulator::{Operated, Target, SPEEDS};
pub(crate) use openecraft_panes::app::simulation_ui::*;

impl App {
    /// Once per frame: the simulation follows the project and the clock.
    pub(super) fn simulation_frame(&mut self, ctx: &egui::Context) {
        if self.closed {
            self.simulation.sim.stop();
            self.simulation.wanted = false;
        }
        if self.simulation.wanted && self.session.opening().is_none() {
            self.simulation_start();
        }
        if let Some(answer) = self.simulation.asking.as_ref().and_then(|ask| plc_ask_window(ask, ctx)) {
            let ask = self.simulation.asking.take().expect("asked");
            if answer {
                self.simulation.allowed.push(ask.key);
                match ask.then {
                    PlcThen::Start => self.simulation_start(),
                    PlcThen::Play(name) => self.simulation_play(&name),
                }
            }
        }
        if !self.simulation.sim.running() {
            return;
        }
        // A scenario played with a PLC outside ends beside the window, also while paused.
        if self.simulation.sim.poll() {
            ctx.request_repaint();
        }
        if self.simulation.sim.follow(&self.session.prj, &self.session.analysis, &self.plugins) {
            self.notify(ctx, tr("The project changed: the simulation starts at rest again"));
        }
        let sim = &mut self.simulation.sim;
        if !sim.paused {
            sim.tick(f64::from(ctx.input(|i| i.stable_dt).min(0.1)));
            self.simulation.phase = ctx.input(|i| i.time).fract() as f32;
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
        // A short circuit comes before the trip it causes.
        for message in self.simulation.sim.shorted() {
            self.notify_warning(ctx, message);
        }
        for (tag, _, current) in self.simulation.sim.tripped() {
            self.notify_warning(ctx, tr_fmt!("{} has tripped at {} A", tag, scenario::rounded(current)));
        }
    }

    /// Starts the simulation of the project at rest; of a project just opened as
    /// soon as its analysis is there, the circuit is built from it.
    pub(super) fn simulation_start(&mut self) {
        self.simulation.started = true;
        self.simulation.wanted = self.session.opening().is_some();
        if self.simulation.wanted {
            return;
        }
        // A PLC gateway starts a program: the user allows it once.
        if let Some(ask) = plc_to_allow(&self.plugins, &self.simulation, PlcThen::Start) {
            self.simulation.asking = Some(ask);
            return;
        }
        self.simulation.sim.start(&self.session.prj, &self.session.analysis, &self.plugins);
        self.editor.cancel();
        self.editor.tool = Tool::Select;
        self.editor.selection.clear();
    }

    /// The simulation runs, or starts as soon as the project is analysed.
    pub(super) fn simulation_wanted(&self) -> bool {
        self.simulation.sim.running() || self.simulation.wanted
    }

    /// Run: starts the simulation in its workspace, or ends it.
    pub(super) fn simulation_toggle(&mut self) {
        if self.simulation.sim.running() || self.simulation.wanted {
            self.simulation.sim.stop();
            self.simulation.wanted = false;
        } else if self.workspace == Workspace::Simulation {
            self.simulation_start();
        } else {
            // The workspace starts it.
            self.set_workspace(Workspace::Simulation);
        }
    }

    /// The simulation belongs to its workspace: it starts with it and ends when
    /// another one is chosen.
    pub(super) fn simulation_follows_workspace(&mut self, from: Workspace, to: Workspace) {
        if to == Workspace::Simulation && !self.simulation.sim.running() && !self.closed {
            self.simulation_start();
        } else if from == Workspace::Simulation && to != Workspace::Simulation {
            self.simulation.sim.stop();
            self.simulation.wanted = false;
        }
    }

    /// Another project: the simulation of the one before ends, and in the workspace
    /// of the simulation the new one is simulated from rest, once the simulation was
    /// started in this session.
    pub(super) fn simulation_follows_project(&mut self) {
        self.simulation.sim.stop();
        self.simulation.edit = None;
        self.simulation.motion = None;
        self.simulation.wanted = self.workspace == Workspace::Simulation && self.simulation.started;
    }

    /// What the page shows of the running simulation; while it runs the page cannot
    /// be edited.
    pub(super) fn simulation_on_page(&mut self, page: usize) {
        let live = self.simulation.sim.live(&self.session.prj, &self.session.analysis, page);
        self.editor.show_live(live, self.simulation.phase);
    }

    /// A click on the page while the simulation runs operates the device there; with
    /// Alt it puts a probe at the wire or the symbol, or takes it away.
    pub(super) fn simulation_click(&mut self, ctx: &egui::Context, page: usize, at: openecraft_core::geom::P) {
        self.editor.selection.clear();
        let (hold, probe) = ctx.input(|i| (i.modifiers.shift, i.modifiers.alt));
        let hit = self.editor.hit_for_action(&self.session.prj, page, at);
        if probe {
            let message = match hit.and_then(|id| self.simulation.sim.probe(&self.session.analysis, id)) {
                Some(true) => tr("The timing diagram follows this value now"),
                Some(false) => tr("This value is no longer followed"),
                None => tr("Nothing is measured here"),
            };
            self.notify(ctx, message);
        } else {
            match hit.and_then(|id| self.simulation.sim.target(&self.session.prj, id, at)) {
                Some(Target::Point(point)) => self.simulation_force(ctx, point),
                Some(Target::Device(device)) => self.simulation_operate(ctx, device, hold),
                None => {}
            }
        }
    }

    /// A click on an input or output of the PLC sets it by hand, the next one lets it
    /// go again.
    fn simulation_force(&mut self, ctx: &egui::Context, point: usize) {
        let Some(p) = self.simulation.sim.run().map(|r| r.circuit().points[point].clone()) else { return };
        let name = format!("{} {}", p.address, p.name).trim().to_string();
        let message = if p.analog() {
            tr_fmt!("{} takes a number: set it in the PLC program pane", name)
        } else {
            match self.simulation.sim.force_point(point) {
                Some(value) if value.truth() => tr_fmt!("{} is set on by hand; the next click lets it go", name),
                Some(_) => tr_fmt!("{} is set off by hand; the next click lets it go", name),
                None => tr_fmt!("{} follows the PLC again", name),
            }
        };
        self.notify(ctx, message);
        ctx.request_repaint();
    }

    /// Writes the program of the pane into the project; the simulation starts anew
    /// with it.
    pub(super) fn simulation_apply_program(&mut self, ctx: &egui::Context) {
        let edit = &self.simulation.program;
        let args = Map::from_iter([("program".to_string(), edit.text.clone().into()), ("cycle_ms".to_string(), edit.cycle_ms.max(1).into())]);
        if let Err(e) = simulation_command(&mut self.session, &self.plugins, "set_plc_program", &args) {
            self.notify_error(ctx, e);
        }
    }


    /// What an instrument reads at the wire or the symbol under the pointer.
    pub(super) fn simulation_hover(&mut self, resp: &egui::Response, page: usize) {
        if !self.simulation.sim.running() || !resp.hovered() {
            return;
        }
        let Some(id) = self.editor.hovered(&self.session.prj, page) else { return };
        if let Some(reading) = self.simulation.sim.reading(&self.session.prj, &self.session.analysis, page, id) {
            resp.clone().on_hover_ui_at_pointer(|ui| {
                reading_ui(ui, &reading);
                if reading.position.is_none() {
                    ui.weak(tr("Alt+click follows this value in the timing diagram"));
                }
            });
        }
    }

    /// The entries of Export: the running simulation as pictures and values.
    pub(super) fn simulation_export_menu(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let (prj, an, page) = (&self.session.prj, &self.session.analysis, self.session.page);
        let sim = &self.simulation.sim;
        let Some(time) = sim.with_run(|r| r.time()) else {
            ui.weak(tr("Run the simulation first"));
            return;
        };
        let mut file = None;
        if ui.button(tr("This page in the simulated state (SVG)")).clicked() {
            let svg = sim.with_run(|run| drawings_read(|| snapshot::page_svg(run, prj, an, page)));
            file = svg.map(|svg| ("simulation.svg", ("SVG", "svg"), svg));
        }
        if ui.button(tr("All pages in the simulated state (PDF)")).clicked() {
            let all: Vec<usize> = (0..prj.pages.len()).collect();
            let pdf = sim.with_run(|run| drawings_read(|| openecraft_formats::simulation::pages_pdf(run, prj, an, &all)));
            file = pdf.map(|pdf| ("simulation.pdf", ("PDF", "pdf"), pdf));
        }
        if ui.button(tr("Timing diagram (SVG)")).clicked() {
            file = Some(("timing_diagram.svg", ("SVG", "svg"), Ok(snapshot::timing_svg(&sim.diagram(), time))));
        }
        if ui.button(tr("Recorded values (CSV)")).clicked() {
            file = Some(("simulation.csv", ("CSV", "csv"), Ok(sim.diagram().csv(time))));
        }
        if let Some((name, filter, content)) = file {
            match content {
                Ok(content) => self.export(&ctx, name.into(), filter, content),
                Err(e) => self.notify_error(&ctx, tr_fmt!("Export failed: {}", e)),
            }
            ui.close();
        }
    }

    fn simulation_operate(&mut self, ctx: &egui::Context, device: usize, hold: bool) {
        if self.simulation.sim.operate(device, hold) == Operated::Fixed {
            let tag = self.simulation.sim.run().map(|r| r.circuit().devices[device].tag.clone()).unwrap_or_default();
            self.notify(ctx, tr_fmt!("{} cannot be operated by hand", tag));
        }
        ctx.request_repaint();
    }

    /// The entries of Simulation speed.
    pub(super) fn simulation_speed_menu(&mut self, ui: &mut egui::Ui) {
        if !self.simulation.sim.speed_free() {
            ui.weak(tr("A PLC on its own clock runs in real time."));
            return;
        }
        for speed in SPEEDS {
            let label = if speed == 1.0 { tr("Real time").to_string() } else { format!("1/{}", (1.0 / speed).round()) };
            if ui.selectable_label(self.simulation.sim.speed() == speed, label).clicked() {
                self.simulation.sim.set_speed(speed);
                ui.close();
            }
        }
    }

    /// Plays a scenario from rest; its end stays shown on the page.
    fn simulation_play(&mut self, name: &str) {
        if let Some(ask) = plc_to_allow(&self.plugins, &self.simulation, PlcThen::Play(name.to_string())) {
            self.simulation.asking = Some(ask);
            return;
        }
        self.simulation.sim.play(&self.session.prj, &self.session.analysis, &self.plugins, name);
        self.editor.selection.clear();
        if self.workspace != Workspace::Simulation {
            self.set_workspace(Workspace::Simulation);
        }
    }

    /// The command buttons above the Simulation pane and the time of the run.
    pub(super) fn simulation_toolbar(&mut self, ui: &mut egui::Ui) {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for c in [Cmd::SimulationRun, Cmd::SimulationPause, Cmd::SimulationStep, Cmd::SimulationReset] {
                    self.cmd_button(ui, c);
                }
                if let Some(time) = self.simulation.sim.with_run(|r| r.time()) {
                    ui.label(tr_fmt!("Time: {} s", format!("{:.2}", time)));
                }
            });
        });
    }

    /// Does what the Simulation pane asked.
    pub(super) fn simulation_asked(&mut self, ctx: &egui::Context, out: SimulationOut) {
        for e in out.errors {
            self.notify_error(ctx, e);
        }
        if let Some(device) = out.operate {
            self.simulation_operate(ctx, device, false);
        }
        if let Some((page, id)) = out.jump {
            self.goto(page, id);
        }
        if out.start {
            self.simulation_start();
        }
        if let Some(name) = out.play {
            self.simulation_play(&name);
        }
    }
}

#[cfg(test)]
mod tests;
