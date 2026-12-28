//! The programs of AI agents (`run_code`) beside the window: each runs on a copy of the project on another thread, one
//! at a time, so that the user sees that it runs and can stop it. The editor applies the result as one undo step.

use crate::jobs::{Ctx, Job};
use openecraft_api::output::RUN_CODE;
use openecraft_api::{coded, kind_of, ErrorKind, Plugins};
use openecraft_assistant::endpoint::Incoming;
use openecraft_assistant::host::{check_program_call, project_tools, Offer};
use openecraft_core::branch::Branch;
use openecraft_core::model::Project;
use openecraft_i18n::tr;
use serde_json::{Map, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Who waits for the answer of a program.
pub enum Asker {
    /// The request of the assistant under way.
    Chat,
    /// The agent program that runs the request of the assistant.
    ChatProgram(Incoming),
    /// An agent connected over MCP.
    Agent(Incoming),
}

pub struct Program {
    pub from: Asker,
    /// The project window it was asked for in: its result goes there, whichever is in front when it ends.
    pub project: u32,
    pub code: String,
    pub dry_run: bool,
}

/// Ids left free for the edits made while a program runs.
const IDS: u64 = 1 << 20;

/// What a program made: the project it started from and the one it left.
pub struct Made {
    pub base: Project,
    pub next: Project,
}

impl Made {
    /// The changes of the program and those made meanwhile in `now`, merged as a branch is; an error names what both
    /// changed differently.
    pub fn merged(self, now: &Project) -> Result<Project, String> {
        let mut branch = Branch::fork(RUN_CODE.name, &self.base, 0);
        branch.record(&self.next);
        branch.merge(now, &Default::default()).map_err(|conflicts| {
            let places: Vec<String> = conflicts.iter().take(10).map(|c| format!("{} {}", c.file, c.place)).collect();
            coded(ErrorKind::Failed, format!("The user changed the same things while the program ran, so nothing of it was applied: read the project again and run it on its present state. Changed by both: {}", places.join("; ")))
        })
    }
}

/// The answer of a program with what it made, or its error with the kind: a kind is known to the thread that named it only.
type End = Result<(Value, Option<Box<Made>>), (ErrorKind, String)>;

fn named(e: String) -> (ErrorKind, String) {
    (kind_of(&e), e)
}

/// How a program ended: its answer and, when it changed something, what it made of the project of `generation`.
pub struct Ran {
    /// The project it ran on ([`Program::project`]).
    pub project: u32,
    pub generation: u64,
    pub result: End,
}

struct Running {
    from: Asker,
    project: u32,
    paused: Arc<AtomicBool>,
    generation: u64,
    job: Job<End>,
}

#[derive(Default)]
pub struct Programs {
    waiting: VecDeque<Program>,
    running: Option<Running>,
    /// Those whose project went ([`Programs::forget_project`]), not answered yet.
    ended: VecDeque<(Asker, Ran)>,
}

impl Programs {
    pub fn push(&mut self, program: Program) {
        self.waiting.push_back(program);
    }

    /// The project of the next program, when that can start.
    pub fn due(&self) -> Option<u32> {
        self.waiting.front().filter(|_| self.running.is_none()).map(|p| p.project)
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// The program the chat asked for waits, runs or has its end still to be taken.
    pub fn of_chat(&self) -> bool {
        self.askers().any(|a| matches!(a, Asker::Chat))
    }

    fn askers(&self) -> impl Iterator<Item = &Asker> {
        self.waiting.iter().map(|p| &p.from).chain(self.running.iter().map(|r| &r.from)).chain(self.ended.iter().map(|(from, _)| from))
    }

    /// Starts the next program on `prj`, the project of `generation`. `allowed`: the commands of external plugins the user
    /// always allows; the others are refused, since undo takes back nothing they do outside the project.
    pub fn start(&mut self, ctx: &egui::Context, plugins: Plugins, mut prj: Project, generation: u64, allowed: impl Fn(&str) -> bool + Send + 'static) {
        let Some(Program { from, project, code, dry_run }) = self.waiting.pop_front() else { return };
        let paused = Arc::new(AtomicBool::new(false));
        let hold = paused.clone();
        let base = prj.clone();
        // Its objects get ids the user's edits meanwhile do not reach.
        prj.id_floor.0 = prj.id_floor.0.max(prj.peek_id().1 + IDS);
        prj.id_floor.2 = prj.id_floor.apart();
        let job = Job::start_with(tr("Program of the AI agent").to_string(), ctx, move |job: &Ctx| {
            let tools = project_tools(&plugins);
            let mut check = |_: &Project, name: &str, args: &mut Map<String, Value>| -> Result<(), String> {
                check_program_call(name, args)?;
                let asks = plugins.command(name).is_some_and(|c| c.effect != openecraft_api::Effect::Read && plugins.runs_external(c));
                if asks && !allowed(name) {
                    return Err(coded(ErrorKind::Refused, format!("{name} is a command of an external plugin: call it on its own, so that the user can allow it")));
                }
                Ok(())
            };
            // Where the program looks whether it was stopped it also waits while it is paused.
            let stopped = || {
                while hold.load(Ordering::Acquire) && !job.cancelled() {
                    std::thread::sleep(Duration::from_millis(50));
                }
                job.cancelled()
            };
            let value = openecraft_assistant::codemode::run_on_project(&code, dry_run, &plugins, &tools, &Offer::core(), &mut prj, false, &mut check, &stopped).map_err(named)?;
            let applied = value["applied"] == true;
            Ok((value, applied.then(|| Box::new(Made { base, next: prj }))))
        });
        self.running = Some(Running { from, project, paused, generation, job });
    }

    pub fn is_paused(&self) -> bool {
        self.running.as_ref().is_some_and(|r| r.paused.load(Ordering::Acquire))
    }

    /// Holds the program at its next check.
    pub fn pause(&self) {
        if let Some(r) = &self.running {
            r.paused.store(true, Ordering::Release);
        }
    }

    /// Lets the paused program go on.
    pub fn resume(&self) {
        if let Some(r) = &self.running {
            r.paused.store(false, Ordering::Release);
        }
    }

    /// Merges what the ended program made with the edits made meanwhile, `now` of `project` and `generation`, beside the window: it
    /// ends as the program did ([`Programs::take`]), to be merged again when the user went on.
    pub fn merge(&mut self, ctx: &egui::Context, from: Asker, value: Value, made: Box<Made>, now: Project, (project, generation): (u32, u64)) {
        let job = Job::start_with(tr("Program of the AI agent").to_string(), ctx, move |_: &Ctx| {
            let next = made.merged(&now).map_err(named)?;
            Ok((value, Some(Box::new(Made { base: now, next }))))
        });
        self.running = Some(Running { from, project, paused: Arc::default(), generation, job });
    }

    /// The program that ended, with its asker; once.
    pub fn take(&mut self) -> Option<(Asker, Ran)> {
        if let Some(ended) = self.ended.pop_front() {
            return Some(ended);
        }
        let result = self.running.as_ref()?.job.take()?.unwrap_or_else(|e| Err(named(e)));
        let Running { from, project, generation, .. } = self.running.take()?;
        Some((from, Ran { project, generation, result }))
    }

    /// Stops the program that runs. Its answer is there at once; the thread ends at its next check, what it made is dropped.
    pub fn stop(&mut self) -> Option<(Asker, Ran)> {
        let Running { from, project, generation, job, .. } = self.running.take()?;
        job.cancel();
        let why = (ErrorKind::Cancelled, format!("The user stopped the program ({}); it changed nothing", RUN_CODE.name));
        Some((from, Ran { project, generation, result: Err(why) }))
    }

    /// The project of a window was closed, or another one or a branch took its place: its programs end without a result, so that nothing
    /// of them reaches another project.
    pub fn forget_project(&mut self, project: u32) {
        let mut gone: Vec<Asker> = Vec::new();
        if self.running.as_ref().is_some_and(|r| r.project == project) {
            gone.extend(self.stop().map(|(from, _)| from));
        }
        for p in std::mem::take(&mut self.waiting) {
            if p.project == project { gone.push(p.from) } else { self.waiting.push_back(p) }
        }
        for from in gone {
            let why = (ErrorKind::Cancelled, "The project the program was for was closed, or another one or a branch was opened in its place; it changed nothing".to_string());
            self.ended.push_back((from, Ran { project, generation: 0, result: Err(why) }));
        }
    }

    /// The request of the chat was stopped: so are its programs.
    pub fn stop_chat(&mut self) {
        let chat = |a: &Asker| !matches!(a, Asker::Agent(_));
        let mut gone: Vec<Asker> = Vec::new();
        for p in std::mem::take(&mut self.waiting) {
            if chat(&p.from) { gone.push(p.from) } else { self.waiting.push_back(p) }
        }
        for (from, ran) in std::mem::take(&mut self.ended) {
            if chat(&from) { gone.push(from) } else { self.ended.push_back((from, ran)) }
        }
        if self.running.as_ref().is_some_and(|r| chat(&r.from)) {
            gone.extend(self.stop().map(|(from, _)| from));
        }
        for from in gone {
            if let Asker::ChatProgram(incoming) = from {
                super::refuse(incoming, ErrorKind::Cancelled, "The user stopped the request.");
            }
        }
    }
}
